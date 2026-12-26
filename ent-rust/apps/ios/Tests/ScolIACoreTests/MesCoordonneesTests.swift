import XCTest
@testable import ScolIACore

/// « Mes coordonnées » (socle 4, A2) : miroir de `MesCoordonneesTest.kt`.
final class MesCoordonneesTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func me(_ role: String, eleve: String? = nil) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: eleve, passkeyCount: 1, portee: "complete")
    }

    let liste = #"{"adresses_masquees":false,"coordonnees":[{"id":"c2","type_":"mobile","valeur":"+33612345678","libelle":null,"usages":["notifications","urgence"],"principal":false,"verifiee_le":null,"verification_voie":null,"a_verifier":false,"delivrabilite":"inconnue","source":"personne","du":"2026-09-02T08:00:00Z","au":null,"remplace_id":null},{"id":"c1","type_":"email","valeur":"a@b.fr","libelle":"Perso","usages":["connexion","notifications"],"principal":true,"verifiee_le":"2026-09-01T08:00:00Z","verification_voie":"email","a_verifier":false,"delivrabilite":"ok","source":"personne","du":"2026-09-01T08:00:00Z","au":null,"remplace_id":null},{"id":"c0","type_":"email","valeur":"ancien@b.fr","libelle":null,"usages":[],"principal":false,"verifiee_le":null,"verification_voie":null,"a_verifier":true,"delivrabilite":"ok","source":"personne","du":"2026-01-01T08:00:00Z","au":"2026-09-01T08:00:00Z","remplace_id":null}]}"#

    func testLectureEtCoordonneesEnVigueur() async throws {
        let s = FauxServeur(["GET /dossier/moi/coordonnees": (200, liste)])
        let l = try await client(s).mesCoordonnees()
        let v = MesCoordonnees.enVigueur(l.coordonnees)
        XCTAssertEqual(v.map(\.id), ["c1", "c2"])
        XCTAssertEqual(MesCoordonnees.libelleVerification(v[0]), "Vérifiée")
        XCTAssertEqual(MesCoordonnees.libelleVerification(v[1]), "Déclarée, non vérifiée")
        XCTAssertEqual(MesCoordonnees.libelleVerification(l.coordonnees[2]), "À vérifier : la valeur n'a pas pu être contrôlée")
        XCTAssertEqual(MesCoordonnees.usagesModifiables(v[0]), ["notifications"])
        XCTAssertEqual(MesCoordonnees.libelleUsage("connexion"), "Connexion à mon compte")
        XCTAssertEqual(MesCoordonnees.libelleType("mobile"), "Téléphone mobile")
    }

    func testSaisieBornee() {
        XCTAssertNil(MesCoordonnees.saisie(type: "inconnu", valeur: "a@b.fr", libelle: "", usages: []))
        XCTAssertNil(MesCoordonnees.saisie(type: "email", valeur: "  ", libelle: "", usages: []))
        XCTAssertNil(MesCoordonnees.saisie(type: "email", valeur: String(repeating: "x", count: MesCoordonnees.valeurMax + 1), libelle: "", usages: []))
        XCTAssertNil(MesCoordonnees.saisie(type: "email", valeur: "a@b.fr", libelle: String(repeating: "l", count: MesCoordonnees.libelleMax + 1), usages: []))
        XCTAssertEqual(MesCoordonnees.saisie(type: "email", valeur: " a@b.fr ", libelle: " Travail ", usages: ["notifications", "connexion"]),
                       CoordonneeSaisie(type_: "email", valeur: "a@b.fr", libelle: "Travail", usages: ["notifications"]))
        XCTAssertEqual(MesCoordonnees.basculer(["notifications", "urgence"], "notifications"), ["urgence"])
        XCTAssertEqual(MesCoordonnees.basculer(["urgence"], "facturation"), ["urgence", "facturation"])
    }

    func testAjouterRemplacerUsagesRetirer() async throws {
        let coord = #"{"id":"c3","type_":"email","valeur":"n@b.fr","libelle":null,"usages":["notifications"],"principal":false,"verifiee_le":null,"verification_voie":null,"a_verifier":false,"delivrabilite":"inconnue","source":"personne","du":"2026-10-01T08:00:00Z","au":null,"remplace_id":null}"#
        let s = FauxServeur([
            "POST /dossier/moi/coordonnees": (201, coord),
            "PUT /dossier/moi/coordonnees/c3": (200, coord),
            "POST /dossier/moi/coordonnees/c3/usages": (200, coord),
            "POST /dossier/moi/coordonnees/c3/retirer": (204, ""),
        ])
        let c = client(s)
        let ajoutee = try await c.ajouterCoordonnee(CoordonneeSaisie(type_: "email", valeur: "n@b.fr", usages: ["notifications"]), cle: "k1")
        XCTAssertEqual(ajoutee.id, "c3")
        let corps = String(data: s.recues.last?.corps ?? Data(), encoding: .utf8) ?? ""
        for morceau in [#""type_":"email""#, #""valeur":"n@b.fr""#, #""usages":["notifications"]"#] { XCTAssertTrue(corps.contains(morceau), corps) }
        _ = try await c.remplacerCoordonnee("c3", CoordonneeRemplacement(valeur: "m@b.fr"), cle: "k2")
        XCTAssertEqual(String(data: s.recues.last?.corps ?? Data(), encoding: .utf8), #"{"nature":"remplacement","valeur":"m@b.fr"}"#)
        _ = try await c.usagesCoordonnee("c3", CoordonneeUsages(usages: ["urgence"]), cle: "k3")
        XCTAssertTrue((String(data: s.recues.last?.corps ?? Data(), encoding: .utf8) ?? "").contains(#""usages":["urgence"]"#))
        try await c.retirerCoordonnee("c3", cle: "k4")
        XCTAssertEqual(s.recues.last?.methode, "POST")
        XCTAssertEqual(MesCoordonnees.intention("retirer", "c3"), "mes-coordonnees-retirer:c3")
        // Des usages différents sont un autre geste ; le même choix dans un autre ordre est le même.
        func usages(_ u: [String]) -> String { MesCoordonnees.intentionUsages("c3", CoordonneeUsages(usages: u, principal: false)) }
        XCTAssertEqual(usages(["urgence", "facturation"]), usages(["facturation", "urgence"]))
        XCTAssertNotEqual(usages(["urgence"]), usages(["facturation"]))
        XCTAssertTrue(usages(["urgence"]).hasPrefix(MesCoordonnees.familleUsages("c3")))
    }

    func testLeModuleSeMontreAuxFamillesEtAuxEleves() {
        XCTAssertTrue(Capacites.espace(me: me("parent"), droits: []).contient(.mesCoordonnees))
        XCTAssertTrue(Capacites.espace(me: me("eleve", eleve: "el1"), droits: []).contient(.mesCoordonnees))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: []).contient(.mesCoordonnees))
    }

    func testFixturesDuContratDecodeesParLeVraiClient() async throws {
        try await ContratModule.verifier("mes_coordonnees", cas: [
            "liste": { _ = try await $0.mesCoordonnees() },
            "ajouter": { _ = try await $0.ajouterCoordonnee(CoordonneeSaisie(type_: "email", valeur: "n@b.fr")) },
            "remplacer": { _ = try await $0.remplacerCoordonnee("c1", CoordonneeRemplacement(valeur: "m@b.fr")) },
            "usages": { _ = try await $0.usagesCoordonnee("c1", CoordonneeUsages(usages: ["urgence"])) },
            "retirer": { try await $0.retirerCoordonnee("c1") },
        ])
    }
}
