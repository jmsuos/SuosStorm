fn main() {
    println!("cargo:rerun-if-changed=assets/suosstorm.ico");
    // Icoon + versie-info in de .exe insluiten (alleen bij bouwen op Windows).
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/suosstorm.ico");
        res.set("ProductName", "SuosStorm");
        res.set("FileDescription", "SuosStorm IDE");
        res.set("CompanyName", "SuosStorm");
        if let Err(e) = res.compile() {
            println!("cargo:warning=Icoon niet ingesloten ({e}); de app werkt gewoon.");
        }
    }
}
