#[derive(Default)]
pub struct Layers {
    pub seq: u32,
    first: usize,
    values: Vec<u32>,
    offset: u32,
}
impl Layers {
    pub fn change(&mut self, action: u8) {
        self.seq += 1;
        match action {
            0 => {
                self.values.resize(240, 0);
                self.values[self.first] += 1;
            }
            1 => self.offset += 1,
            2 => self.first = (self.first + 1) % 240,
            _ => *self = Self::default(),
        }
    }
    pub fn row(&self, i: usize) -> [String; 3] {
        let id = (self.first + i) % 240;
        let v = (self.offset + self.values.get(id).copied().unwrap_or(0)) as usize;
        let label = [
            "Forest",
            "Butterfly",
            "Key light",
            "Camera",
            "Character",
            "Mist",
        ];
        [
            format!("{:03}     {}", id + 1, label[id % 6]),
            format!(
                "X   {:03}      Y   {:03}",
                (id * 19 + v * 7) % 960,
                (id * 13 + v * 5) % 640
            ),
            format!("{:02} %", (id * 17 + v * 3) % 90 + 10),
        ]
    }
}
