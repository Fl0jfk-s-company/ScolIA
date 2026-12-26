import XCTest
@testable import ScolIACore

/// « Fiche de rentrée » (socle 4, A8, famille) : miroir de `FicheRentreeTest.kt`.
final class FicheRentreeTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func me(_ role: String) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: nil, passkeyCount: 1, portee: "complete")
    }

    func fiche(_ id: String, _ annee: String, _ etat: String, _ a: String, _ b: String) -> String {
        #"{"id":"\#(id)","annee_scolaire":"\#(annee)","message":"Merci de vérifier.","cloture_prevue_le":"2026-09-15","etat":"\#(etat)","enfants":[{"eleve_id":"e1","prenom":"Léa"},{"eleve_id":"e2","prenom":"Tom"}],"sections":[{"section":"adresse","etat":"\#(a)","remarque":null,"repondue_le":null},{"section":"urgence","etat":"\#(b)","remarque":"Nouveau numéro","repondue_le":null}],"envoyee_le":null}"#
    }

    func testLectureTriEtResume() async throws {
        let s = FauxServeur(["GET /fiche-rentree/mes-fiches": (200, "[\(fiche("f1", "2025-2026", "envoyee", "inchange", "modifie")),\(fiche("f2", "2026-2027", "en_cours", "inchange", "a_faire"))]")])
        let l = FicheRentreeMobile.trier(try await client(s).mesFichesRentree())
        XCTAssertEqual(l.map(\.id), ["f2", "f1"])
        XCTAssertTrue(FicheRentreeMobile.modifiable(l[0]))
        XCTAssertFalse(FicheRentreeMobile.modifiable(l[1]))
        XCTAssertEqual(FicheRentreeMobile.resumeRestant(l[0]), "Il reste 1 section à confirmer.")
        XCTAssertFalse(FicheRentreeMobile.peutEnvoyer(l[0]))
        XCTAssertEqual(FicheRentreeMobile.libelleEnfants(l[0].enfants), "Léa et Tom")
        XCTAssertEqual(FicheRentreeMobile.libelleEnfants([]), "vos enfants")
        XCTAssertEqual(FicheRentreeMobile.libelleEnfants(l[0].enfants + [EnfantFiche(eleveId: "e3", prenom: "Zoé")]), "Léa, Tom et Zoé")
        XCTAssertEqual(FicheRentreeMobile.resumeSection(l[1].sections[1]), "Ça a changé : Nouveau numéro")
        XCTAssertEqual(FicheRentreeMobile.resumeSection(l[0].sections[1]), "Sans réponse")
        XCTAssertEqual(FicheRentreeMobile.libelleSection("adresse"), "Votre adresse")
        XCTAssertEqual(FicheRentreeMobile.libelleEtat("envoyee"), "Envoyée à l'établissement")
    }

    func testRemarqueBornee() {
        XCTAssertNil(FicheRentreeMobile.modifie("   "))
        XCTAssertNil(FicheRentreeMobile.modifie(String(repeating: "x", count: FicheRentreeMobile.remarqueMax + 1)))
        XCTAssertEqual(FicheRentreeMobile.modifie(" Nouveau numéro "), ReponseSectionSaisie(etat: "modifie", remarque: "Nouveau numéro"))
        XCTAssertEqual(FicheRentreeMobile.inchange, ReponseSectionSaisie(etat: "inchange"))
    }

    func testRepondreEtEnvoyer() async throws {
        let s = FauxServeur([
            "PUT /fiche-rentree/mes-fiches/f2/sections/urgence": (200, fiche("f2", "2026-2027", "en_cours", "inchange", "inchange")),
            "POST /fiche-rentree/mes-fiches/f2/envoyer": (200, fiche("f2", "2026-2027", "envoyee", "inchange", "inchange")),
        ])
        let c = client(s)
        let f = try await c.repondreSectionFiche("f2", "urgence", FicheRentreeMobile.inchange, cle: "k1")
        XCTAssertEqual(String(data: s.recues.last?.corps ?? Data(), encoding: .utf8), #"{"etat":"inchange"}"#)
        XCTAssertTrue(FicheRentreeMobile.peutEnvoyer(f))
        let e = try await c.envoyerFicheRentree("f2", cle: "k2")
        XCTAssertEqual(e.etat, "envoyee")
        XCTAssertEqual(FicheRentreeMobile.intention("envoyer", "f2"), "fiche-rentree-envoyer:f2")
        // Une remarque corrigée est une autre intention, de la même famille que « rien n'a changé ».
        let cles = [FicheRentreeMobile.inchange, ReponseSectionSaisie(etat: "modifie", remarque: "a"), ReponseSectionSaisie(etat: "modifie", remarque: "b")]
            .map { FicheRentreeMobile.intentionRepondre("f2", "adresse", $0) }
        XCTAssertEqual(Set(cles).count, 3)
        XCTAssertTrue(cles.allSatisfy { $0.hasPrefix(FicheRentreeMobile.familleRepondre("f2", "adresse")) })
    }

    func testLeModuleSeMontreAuxFamillesSeulement() {
        XCTAssertTrue(Capacites.espace(me: me("parent"), droits: []).contient(.ficheRentree))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: []).contient(.ficheRentree))
    }

    func testFixturesDuContratDecodeesParLeVraiClient() async throws {
        try await ContratModule.verifier("fiche_rentree", cas: [
            "liste": { _ = try await $0.mesFichesRentree() },
            "repondre": { _ = try await $0.repondreSectionFiche("f1", "adresse", FicheRentreeMobile.inchange) },
            "envoyer": { _ = try await $0.envoyerFicheRentree("f1") },
        ])
    }
}
