//! Optional timestamps bracketing Ganesh submissions on the graphics queue.
//! Intervals can include queue starvation while the host records drawing.

use super::Vulkan;
use ash::vk;
use std::sync::Arc;

const CAPACITY: usize = 4;

#[derive(Clone, Copy, Default)]
struct Batch {
    begin: vk::CommandBuffer,
    end: vk::CommandBuffer,
    done: vk::Fence,
}

enum State {
    Ready,
    Active,
    Disabled,
}

pub(super) struct Timers {
    vk: Arc<Vulkan>,
    commands: vk::CommandPool,
    queries: vk::QueryPool,
    batches: [Batch; CAPACITY],
    oldest: usize,
    pending: usize,
    state: State,
    mask: u64,
    period: f64,
}

impl Timers {
    pub(super) fn new(vk: Arc<Vulkan>) -> Option<Self> {
        let (bits, period) = vk.timestamp?;
        if !(1..=64).contains(&bits) || !period.is_finite() || period <= 0.0 {
            return None;
        }
        let mut timers = Self {
            vk,
            commands: vk::CommandPool::null(),
            queries: vk::QueryPool::null(),
            batches: [Batch::default(); CAPACITY],
            oldest: 0,
            pending: 0,
            state: State::Ready,
            mask: u64::MAX >> (64 - bits),
            period: f64::from(period),
        };
        timers.record().ok()?;
        Some(timers)
    }

    fn record(&mut self) -> Result<(), vk::Result> {
        let device = &self.vk.device;
        let count = (CAPACITY * 2) as u32;
        let commands = vk::CommandPoolCreateInfo::default().queue_family_index(self.vk.family);
        let queries = vk::QueryPoolCreateInfo::default()
            .query_type(vk::QueryType::TIMESTAMP)
            .query_count(count);
        // SAFETY: All handles belong to this graphics family and device. Each
        // pair exclusively uses two queries. Drop covers partial allocation.
        unsafe {
            self.commands = device.create_command_pool(&commands, None)?;
            self.queries = device.create_query_pool(&queries, None)?;
            let allocate = vk::CommandBufferAllocateInfo::default()
                .command_pool(self.commands)
                .level(vk::CommandBufferLevel::PRIMARY)
                .command_buffer_count(count);
            let buffers = device.allocate_command_buffers(&allocate)?;
            let record = vk::CommandBufferBeginInfo::default();
            for (index, batch) in self.batches.iter_mut().enumerate() {
                let first = index * 2;
                batch.begin = buffers[first];
                batch.end = buffers[first + 1];
                batch.done = device.create_fence(&vk::FenceCreateInfo::default(), None)?;
                device.begin_command_buffer(batch.begin, &record)?;
                device.cmd_reset_query_pool(batch.begin, self.queries, first as u32, 2);
                device.cmd_write_timestamp(
                    batch.begin,
                    vk::PipelineStageFlags::TOP_OF_PIPE,
                    self.queries,
                    first as u32,
                );
                device.end_command_buffer(batch.begin)?;
                device.begin_command_buffer(batch.end, &record)?;
                device.cmd_write_timestamp(
                    batch.end,
                    vk::PipelineStageFlags::BOTTOM_OF_PIPE,
                    self.queries,
                    first as u32 + 1,
                );
                device.end_command_buffer(batch.end)?;
            }
        }
        Ok(())
    }

    pub(super) fn start(&mut self) -> (bool, Option<u32>) {
        if !matches!(self.state, State::Ready) {
            return (false, None);
        }
        let Ok(sample) = self.collect() else {
            self.state = State::Disabled;
            return (false, None);
        };
        if self.pending == CAPACITY {
            return (false, sample);
        }
        let batch = self.batches[(self.oldest + self.pending) % CAPACITY];
        if self.submit(batch.begin, vk::Fence::null()).is_err() {
            self.state = State::Disabled;
            return (false, sample);
        }
        self.state = State::Active;
        (true, sample)
    }

    pub(super) fn end(&mut self) {
        if !matches!(self.state, State::Active) {
            return;
        }
        let batch = self.batches[(self.oldest + self.pending) % CAPACITY];
        if self.submit(batch.end, batch.done).is_err() {
            self.state = State::Disabled;
            return;
        }
        self.pending += 1;
        self.state = State::Ready;
    }

    fn submit(&self, buffer: vk::CommandBuffer, fence: vk::Fence) -> Result<(), vk::Result> {
        let buffers = [buffer];
        let submit = vk::SubmitInfo::default().command_buffers(&buffers);
        // SAFETY: Driver serializes access to the same queue as Ganesh. A slot
        // is reused only after its end fence signals and has been reset.
        unsafe { self.vk.device.queue_submit(self.vk.queue, &[submit], fence) }
    }

    fn collect(&mut self) -> Result<Option<u32>, vk::Result> {
        let device = &self.vk.device;
        let mut latest = None;
        while self.pending != 0 {
            let fence = self.batches[self.oldest].done;
            let mut stamps = [0_u64; 2];
            // SAFETY: Checking the end fence first also prevents observing
            // stale results before the GPU executes the next query reset.
            // Neither fence status nor this query uses a blocking wait.
            unsafe {
                if !device.get_fence_status(fence)? {
                    break;
                }
                match device.get_query_pool_results(
                    self.queries,
                    (self.oldest * 2) as u32,
                    &mut stamps,
                    vk::QueryResultFlags::TYPE_64,
                ) {
                    Err(vk::Result::NOT_READY) => break,
                    other => other?,
                }
                device.reset_fences(&[fence])?;
            }
            let ticks = stamps[1].wrapping_sub(stamps[0]) & self.mask;
            let ns = (ticks as f64 * self.period).round();
            if ns < f64::from(u32::MAX) {
                latest = Some(ns as u32);
            }
            self.oldest = (self.oldest + 1) % CAPACITY;
            self.pending -= 1;
        }
        Ok(latest)
    }
}

impl Drop for Timers {
    fn drop(&mut self) {
        let device = &self.vk.device;
        // SAFETY: The queue also covers unmatched begin markers after an
        // interrupted frame. Destroying the pool releases all command buffers.
        // Vulkan allows null destruction handles during partial initialization.
        unsafe {
            if self.pending != 0 || !matches!(self.state, State::Ready) {
                let _ = device.queue_wait_idle(self.vk.queue);
            }
            device.destroy_command_pool(self.commands, None);
            device.destroy_query_pool(self.queries, None);
            for batch in &self.batches {
                device.destroy_fence(batch.done, None);
            }
        }
    }
}
