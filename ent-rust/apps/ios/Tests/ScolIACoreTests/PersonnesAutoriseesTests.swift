import XCTest
@testable import ScolIACore

/// Personnes autorisées de l'enfant, côté famille (socle 4, lecture seule), miroir de `PersonnesAutoriseesTest.kt`.
final class PersonnesAutoriseesTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func me(_ role: String, eleve: String? = nil) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: eleve, passkeyCount: 1, portee: "complete")
    }

    let json = """
    [{"id":"c2","personne":{"id":"p2","nom":"Martin","prenom":"Paul","civilite":"M.","email":null,"telephone":"06 11 22 33 44","telephone_2":"06 11 22 33 44","adresse":null,"a_compte":false,"represente_eleve":false,"fusionnee_dans":null},"relation":"voisin","ordre":2,"peut_recuperer":true,"statut":"propose","commentaire":null},
     {"id":"c1","personne":{"id":"p1","nom":"Durand","prenom":"Anne","civilite":"Mme","telephone":null,"a_compte":true,"represente_eleve":false,"fusionnee_dans":null},"relation":"grand-mère","ordre":1,"peut_recuperer":true,"statut":"valide","commentaire":"Le mercredi"},
     {"id":"c3","personne":{"id":"p3","nom":"Petit","prenom":null,"telephone":"07 00 00 00 00"},"relation":"","ordre":3,"peut_recuperer":false,"statut":"valide"}]
    """

    func testModulePourLaFamilleSeulement() {
        XCTAssertTrue(Capacites.espace(me: me("parent"), droits: []).contient(.personnesAutorisees))
        XCTAssertFalse(Capacites.espace(me: me("eleve", eleve: "el1"), droits: []).contient(.personnesAutorisees))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: [Droit(action: "cahier.ecrire", portee: "mes_classes")]).contient(.personnesAutorisees))
        XCTAssertEqual(Capacites.espace(me: me("parent"), droits: []).modules.last, .profil)
    }

    func testDecodeOrdonneEtLibelle() async throws {
        let s = FauxServeur(["GET /dossier/eleves/e1/contacts": (200, json)])
        let l = try await client(s).contactsEleve("e1")
        XCTAssertEqual(l.count, 3)
        let o = PersonnesAutorisees.ordonner(l)
        XCTAssertEqual(o.map(\.id), ["c1", "c2", "c3"])
        XCTAssertEqual(PersonnesAutorisees.nbAutorisees(l), 1)
        XCTAssertEqual(PersonnesAutorisees.nom(o[0]), "Mme Anne Durand")
        XCTAssertEqual(PersonnesAutorisees.nom(o[2]), "Petit")
        XCTAssertEqual(PersonnesAutorisees.detail(o[0]), "Grand-mère · Autorisée à récupérer l'enfant")
        XCTAssertEqual(PersonnesAutorisees.detail(o[2]), "Contact d'urgence seulement")
        XCTAssertEqual(PersonnesAutorisees.detail(o[1]), "Voisin · En attente de confirmation par l'établissement")
    }

    func testTelephonesSansDoublon() async throws {
        let s = FauxServeur(["GET /dossier/eleves/e1/contacts": (200, json)])
        let l = try await client(s).contactsEleve("e1")
        XCTAssertEqual(PersonnesAutorisees.telephones(l.first { $0.id == "c2" }!), ["06 11 22 33 44"])
        XCTAssertEqual(PersonnesAutorisees.telephones(l.first { $0.id == "c1" }!), [])
    }
}
