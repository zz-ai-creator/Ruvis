"""Run from the worktree root, with a matching local Skia cache if offline."""
import hashlib,json,os,shutil,subprocess,sys,time
from pathlib import Path
sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from icu_copy import copy_icu

options={
 'slint':[('fluent-lab/slint','ui-slint-demo','slint'),('fluent-lab/slint','list','slintlist')],
 'pure':[('software-lab','dashboard','pure'),('software-lab','software-lab','list')],
 'fluent':[('fluent-lab','fluent-lab','fluent'),('fluent-list','fluent-list','rulist')]}

def fluent_patch():
    # A sibling Ruvue checkout may depend on a vendored path instead of Git.
    # Both edges must resolve to the exact worktree being measured.
    root = Path(__file__).resolve().parents[2]
    vendor = root.parent / "Ruvue/vendor/ruvis/crates/ruvis"
    if not (vendor / "Cargo.toml").is_file():
        return []
    local = json.dumps((root / "crates/ruvis").as_posix(), ensure_ascii=False)
    return ["--config", f'patch."{vendor.as_uri()}".ruvis.path={local}']


def collect(group,out):
    target=(out/('build-'+group)).resolve()
    target.mkdir(parents=True,exist_ok=False)
    exe=out/'apps'
    exe.mkdir(exist_ok=True)
    env=os.environ.copy()
    env['CARGO_TARGET_DIR']=str(target)
    archive=Path('target')/('native.tar.gz' if group=='slint' else 'webpd.tar.gz')
    if archive.exists():
        env['SKIA_BINARIES_URL']='file://'+archive.resolve().as_posix()
    rows=[]
    for index,(path,binname,name) in enumerate(options[group]):
        args=['--release','--offline','--locked','-j','4','--bin',binname,'--manifest-path','tools/'+path+'/Cargo.toml']
        if group == 'fluent':
            args.extend(fluent_patch())
        if group!='slint':args+=['--features','skia-bundle']
        for kind,opt in [('cold' if index==0 else 'shared',[]),('warm',[]),('app',['--','-Cdebuginfo=0'])]:
            cmd=['cargo','rustc' if opt else 'build']+args+opt
            log=out/(name+'-'+kind+'.log')
            with log.open('wb') as f:
                t=time.perf_counter()
                code=subprocess.call(cmd,stdout=f,stderr=subprocess.STDOUT,env=env)
                elapsed=time.perf_counter()-t
            if code:raise RuntimeError(log.read_text(errors='replace')[-1500:])
            src=target/'release'/(binname+'.exe')
            if kind in ['cold','shared']:
                if group!='slint' and os.name=='nt':
                    copy_icu(src.parent,exe)
                shutil.copyfile(src,exe/(name+'.exe'))
            data=dict(name=name,kind=kind,sec=round(elapsed,3),bytes=src.stat().st_size,
                   sha=hashlib.sha256(src.read_bytes()).hexdigest(),command=cmd)
            rows.append(data)
            (out/('build-'+group+'.json')).write_text(json.dumps(rows,indent=2))
            print(data,flush=True)
if __name__=='__main__':
    for name in sys.argv[2:]:collect(name,Path(sys.argv[1]))
