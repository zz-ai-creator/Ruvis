from pathlib import Path
import tempfile, artifact, unittest

class Probe(unittest.TestCase):
    def test_repeat(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            cache = root / 'target/probe-artifact'
            cache.mkdir(parents=True)
            (cache / 'old').write_text('cached')
            from contextlib import chdir
            with chdir(root):
                for f in ('LICENSE','renderer.log','platform_probe.wasm','probe.html'):
                    Path(f).write_text('first')
                def run():
                    return artifact.archive(Path('.'), True, {}, root)
                a = run()
                Path('probe.html').write_text('second')
                b = run()
                self.assertNotEqual(a, b)
                self.assertEqual((a / 'probe.html').read_text(), 'first')
                self.assertEqual((b / 'probe.html').read_text(), 'second')
                self.assertFalse((b / 'old').exists())
                self.assertEqual((cache / 'old').read_text(), 'cached')
                self.assertNotEqual((a/'SHA256SUMS').read_bytes(), (b/'SHA256SUMS').read_bytes())

if __name__ == '__main__':
    unittest.main()
