import XCTest
@testable import ScolIACore

/// Famille, « Signaler un changement » (socle 4, A7), miroir de `DemandesFamilleTest.kt`.
final class DemandesFamilleTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func me(_ role: String) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: nil, passkeyCount: 1, portee: "complete")
    }

    func testModuleFamilleSeulement() {
        XCTAssertTrue(Capacites.espace(me: me("parent"), droits: []).contient(.changements))
        XCTAssertFalse(Capacites.espace(me: me("eleve"), droits: []).contient(.changements))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: []).contient(.changements))
    }

    func testSeulsLesChampsDeLaCiblePartent() {
        XCTAssertFalse(DemandesFamille.cibles(peutAutoriserSorties: false).contains("remise"))
        var s = SaisieChangement()
        s.adresse = " 1 rue A "; s.nom = "Roy"; s.texte = "secret"; s.telephone = "0600000000"
        XCTAssertEqual(DemandesFamille.corps(eleveId: "e", cible: "adresse", s)?.champs, ChampsDemande(adresse: "1 rue A"))
        XCTAssertNil(DemandesFamille.corps(eleveId: "e", cible: "contact_urgence", s))
    }

    func testAssuranceExigeDatesEtGarantie() {
        var s = SaisieChangement()
        s.assureur = "MAE"; s.du = "01/09/2027"; s.au = "31/08/2028"
        XCTAssertEqual(DemandesFamille.corps(eleveId: "e", cible: "assurance", s)?.champs.du, "2027-09-01")
        s.civile = false
        XCTAssertNil(DemandesFamille.corps(eleveId: "e", cible: "assurance", s))
    }

    func testRelireDeposerRetirer() async throws {
        let liste = #"[{"id":"d1","eleve_id":"e","eleve_nom":"Léa Roy","cible":"adresse","champs":{"adresse":"1 rue A"},"statut":"en_attente","decision_motif":null,"cree_le":"2027-03-08T14:30:00Z","demandeur":null,"alertes":[]}]"#
        let s = FauxServeur([
            "GET /dossier/demandes-famille/mes": (200, liste),
            "POST /dossier/demandes-famille/mes": (201, ""),
            "POST /dossier/demandes-famille/mes/d1/retirer": (204, ""),
        ])
        let lues = try await client(s).mesDemandesFamille()
        XCTAssertTrue(DemandesFamille.retirable(lues[0]))
        XCTAssertEqual(DemandesFamille.resume(lues[0].champs), "1 rue A")
        try await client(s).deposerDemandeFamille(DemandeFamilleBody(eleveId: "e", cible: "adresse", champs: ChampsDemande(adresse: "2 rue B")), cle: "k1")
        XCTAssertEqual(s.recues.last?.entetes["Idempotency-Key"], "k1")
        try await client(s).retirerDemandeFamille("d1")
        XCTAssertEqual(s.recues.last?.entetes["Idempotency-Key"], "cle-neuve")
    }
}
