//! `cargo run -p ent-ia --example evals` : imprime le rapport des évaluations (fournisseur simulé, sans réseau).
fn main() {
    let r = ent_ia::evals::executer();
    print!("{}", r.texte());
    if !r.tout_passe() {
        std::process::exit(1);
    }
}
