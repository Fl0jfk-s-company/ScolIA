//! Client web de la trésorerie (socle 48, CG7b) face à une réponse sans corps. Ni base ni backend : un serveur minimal local
//! rend exactement ce que rend `ent-api` (`StatusCode::NO_CONTENT`) pour l'annulation d'une opération de caisse.

use std::io::{Read, Write};
use std::net::TcpListener;

use ent_web_api::ApiClient;
use uuid::Uuid;

/// Un 204 est un succès : l'écran recharge la caisse au lieu d'afficher une erreur sur une opération déjà annulée.
#[tokio::test]
async fn annuler_une_operation_de_caisse_accepte_un_204_sans_corps() {
    let ecoute = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", ecoute.local_addr().unwrap());
    let serveur = std::thread::spawn(move || {
        let (mut flux, _) = ecoute.accept().unwrap();
        let mut tampon = [0u8; 4096];
        let n = flux.read(&mut tampon).unwrap();
        flux.write_all(b"HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n")
            .unwrap();
        String::from_utf8_lossy(&tampon[..n]).into_owned()
    });
    let id = Uuid::from_u128(7);
    let r = ApiClient::new(base, None)
        .tre_annuler_operation(id, "Saisie en double")
        .await;
    assert!(r.is_ok(), "{r:?}");
    let requete = serveur.join().unwrap();
    assert!(
        requete.starts_with("POST ")
            && requete.contains(&format!("/comptabilite/tresorerie/operations/{id}/annuler")),
        "{requete}"
    );
}
