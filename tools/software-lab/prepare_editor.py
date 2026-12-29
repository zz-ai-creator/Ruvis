"""Build a local test copy of the native Vaymuu example. Run in the Ruvis root.
Supply the directory containing forest.png and wings.png as the sole argument.
No production files are edited. Refuse to overwrite a previous run.
"""
import sys
from pathlib import Path
import shutil
d=Path('target/editor')
src=Path('../ALive6-Vaymuu/ui')
if len(sys.argv)!=2 or not (src/'rust-scene-editor/src/App.rv').is_file():
    sys.exit("Run at worktree root with a local editor assets directory")
assets=Path(sys.argv[1])
assert all((assets/f).is_file() for f in ('forest.png','wings.png'))
d.mkdir(parents=True,exist_ok=False)
shutil.copytree(src/'rust-scene-editor',d/'app',ignore=shutil.ignore_patterns('target','.git','*.exe'))
shutil.copytree(src/'ruvue-scene-editor/src',d/'ruvue-scene-editor/src',dirs_exist_ok=True)
(d/'assets').mkdir()
for name in ('forest.png','wings.png'):
    shutil.copyfile(assets/name,d/'assets'/name)
d=d/'app'
p=d/'Cargo.toml'
# The bitmap-only copy must not forward the source editor's hardware features.
s=p.read_text().replace('../../../Ruvis/','../../../').replace('../../../Ruvue/','../../../../Ruvue/').replace('../../../Rufluent/','../../../../Rufluent/')
s=s[:s.index('renderer.backend=')]+'renderer.backend="software"\n\n[features]\ndefault=[]\n\n'+s[s.index('[dependencies]'):]
s=s.replace('[dependencies]','[dependencies]\nruvue-runtime={path="../../../../Ruvue/crates/ruvue-runtime"}').replace('ruvis={path="../../../crates/ruvis"}','ruvis={path="../../../crates/ruvis",features=["skia-renderer"]}',1)
p.write_text(s+'\n[profile.release]\nstrip=true\n')
shutil.copyfile('tools/fluent-lab/Cargo.lock',d/'Cargo.lock')
p=d/'build.rs'
s=p.read_text().replace('../../../Rufluent','../../../../Rufluent')
s=s[:s.index('    let adapter =')]+'''    let adapter = "";
    let mut generated = generated;
    let init="let mut scene = Scene::new(size.0, size.1, 1.).unwrap();";
    assert_eq!(generated.matches(init).count(),1);
    generated=generated.replacen(init,&format!("{init} scene.set_skia_renderer(true);"),1);
    let needle="// @surface_sync";
    assert_eq!(generated.matches(needle).count(),1);
    generated=generated.replacen(needle, include_str!("src/stage.inc"),1);
    let needle="let presented_frame = move |s: &Scene, stats: &ui::Stats, w: &desktop::Wake| {";
    assert_eq!(generated.matches(needle).count(),1);
    generated=generated.replacen(needle,&format!("{needle} eprintln!(\\"present {{:?}} fallback {{}} draws {{:?}}\\",s.physical_size(),stats.skia_fallback,stats.skia_draws);"),1);
'''+s[s.index('    let hook ='):]
p.write_text(s)
p=d/'src/main.rs'
p.write_text(p.read_text().replace('#[path="../../ruvue-scene-editor/src/texture.rs"]','').replace('mod texture;','').replace('texture::finish();',''))
p=d/'src/editor.rs'
s=p.read_text()
s=s[:s.index('pub static SURFACE')]+'''pub static SURFACE: Mutex<Option<ruvis::ui::SurfaceBitmap>>=Mutex::new(None);
'''+s[s.index('fn open()'):]
s=s[:s.index('        let output =')]+'''        drop(guard);
        *SURFACE.lock().unwrap()=Some(ruvis::ui::SurfaceBitmap::rgba8(pixels.width(),pixels.height(),pixels.into_raw()).map_err(|e|format!("{e:?}"))?);
'''+s[s.index('        doc.revision +='):]
p.write_text(s[:s.index('pub fn source()')])
p=d/'src/stage.inc'
s=p.read_text()
p.write_text(s[:s.index('    if self.stage_instance')]+'''    let _=instance;
    let err=|e|format!("Bitmap: {e:?}");
    scene.set_image_fit(handle,ui::ImageFit::Contain).map_err(err)?;
    scene.set_surface_bitmap(handle,crate::editor::SURFACE.lock().unwrap().clone()).map_err(err)?;
}
''')

shutil.copyfile(Path(__file__).with_name("editor_check.py"),d.parent/"editor_check.py")
