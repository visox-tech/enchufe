//! Pone el icono y los datos que Windows muestra en el Administrador de tareas y en Propiedades.
fn main() {
    println!("cargo:rerun-if-changed=enchufe.ico");
    let mut r = winresource::WindowsResource::new();
    r.set_icon("enchufe.ico").set("FileDescription", "Enchufe").set("ProductName", "Enchufe by Visox");
    r.compile().expect("rc.exe viene con las herramientas de compilación de Windows");
}
