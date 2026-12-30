fn main(){
 println!("cargo:rerun-if-env-changed=SKYDECK_BUNDLE");
 let out=std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
 for file in ["agent.exe","agent-linux"]{
    if let Some(bundle)=std::env::var_os("SKYDECK_BUNDLE"){
        let path=std::path::PathBuf::from(bundle).join(file);
        println!("cargo:rerun-if-changed={}",path.display());
        std::fs::copy(path,out.join(file)).expect("请先构建两个平台的探针");
    }else{std::fs::write(out.join(file),[]).unwrap()}
 }
}
