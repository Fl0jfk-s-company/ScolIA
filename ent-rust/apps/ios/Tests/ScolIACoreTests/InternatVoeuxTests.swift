import XCTest
@testable import ScolIACore

/// « Internat : vœux de cohabitation » (socle 41, famille) : miroir d'`InternatVoeuxTest.kt`.
final class InternatVoeuxTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func me(_ role: String, eleve: String? = nil) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: eleve, passkeyCount: 1, portee: "complete")
    }

    let camarades = #"[{"eleve_id":"c1","prenom":"Camille","nom":"Durand"},{"eleve_id":"c2","prenom":"Inès","nom":"Martin"},{"eleve_id":"c3","prenom":"Noé","nom":"Petit"},{"eleve_id":"c4","prenom":"Zoé","nom":"Roux"}]"#

    func vue(choisis: [String] = ["c1"]) -> VoeuxFamille {
        VoeuxFamille(
            camarades: [CamaradeVoeu(eleveId: "c1", prenom: "Camille", nom: "Durand"), CamaradeVoeu(eleveId: "c2", prenom: "Inès", nom: "Martin"),
                        CamaradeVoeu(eleveId: "c3", prenom: "Noé", nom: "Petit"), CamaradeVoeu(eleveId: "c4", prenom: "Zoé", nom: "Roux")],
            choisis: choisis
        )
    }

    func testAnneesVueEtSaisie() async throws {
        let s = FauxServeur([
            "GET /internat/rentree/voeux/famille/annees": (200, #"[{"annee_id":"a2","libelle":"2027-2028","rentree":"2027-09-01","eleve_id":"e1","prenom":"Léa"},{"annee_id":"a1","libelle":"2026-2027","rentree":"2026-09-01","eleve_id":"e2","prenom":"Adam"},{"annee_id":"a1","libelle":"2026-2027","rentree":"2026-09-01","eleve_id":"e1","prenom":"Léa"}]"#),
            "GET /internat/rentree/voeux/famille?annee_id=a1&eleve_id=e%201": (200, #"{"camarades":\#(camarades),"choisis":["c2","zz"]}"#),
            "PUT /internat/rentree/voeux/famille": (200, #"{"camarades":\#(camarades),"choisis":["c2","c1"]}"#),
        ])
        let c = client(s)
        let annees = InternatVoeux.ordonner(try await c.anneesVoeuxFamille())
        XCTAssertEqual(annees.map { "\($0.eleveId)|\($0.anneeId)" }, ["e2|a1", "e1|a1", "e1|a2"])
        XCTAssertEqual(InternatVoeux.libelleAnnee(annees[0]), "2026-2027 · rentrée le 01/09/2026")
        let v = try await c.voeuxFamille("a1", "e 1")
        XCTAssertEqual(v.tousCamarades.count, 4)
        // Un identifiant que le serveur ne propose pas n'est jamais repris dans le brouillon.
        XCTAssertEqual(InternatVoeux.choixInitiaux(v), ["c2"])
        let a = VoeuxAnneeFamille(anneeId: "a1", libelle: "2026-2027", rentree: "2026-09-01", eleveId: "e1", prenom: "Léa")
        let saisie = InternatVoeux.corps(a, ["c2", "c1"])
        let r = try await c.saisirVoeuxFamille(saisie, cle: "k1")
        XCTAssertEqual(r.choisis, ["c2", "c1"])
        let corps = String(data: s.recues.last?.corps ?? Data(), encoding: .utf8) ?? ""
        for morceau in [#""annee_id":"a1""#, #""eleve_id":"e1""#, #""avec":["c2","c1"]"#] {
            XCTAssertTrue(corps.contains(morceau), corps)
        }
        XCTAssertEqual(InternatVoeux.intention(a, ["c2", "c1"]), "internat-voeux:e1:a1:c2,c1")
        XCTAssertEqual(InternatVoeux.famille(a), "internat-voeux:e1:a1:")
    }

    func testBrouillonAjouterRetirerMonterEtMaximum() {
        let v = vue()
        var choix = InternatVoeux.choixInitiaux(v)
        XCTAssertFalse(InternatVoeux.modifie(v, choix))
        choix = InternatVoeux.ajouter(choix, "c2")
        choix = InternatVoeux.ajouter(choix, "c2")  // pas de doublon
        choix = InternatVoeux.ajouter(choix, "c3")
        XCTAssertEqual(choix, ["c1", "c2", "c3"])
        XCTAssertEqual(InternatVoeux.ajouter(choix, "c4"), ["c1", "c2", "c3"])  // trois au plus
        XCTAssertTrue(InternatVoeux.proposables(v, choix).isEmpty)
        XCTAssertTrue(InternatVoeux.modifie(v, choix))
        choix = InternatVoeux.monter(choix, "c3")
        XCTAssertEqual(choix, ["c1", "c3", "c2"])
        XCTAssertEqual(InternatVoeux.monter(choix, "c1"), choix)  // le premier ne monte pas
        XCTAssertEqual(InternatVoeux.monter(choix, "inconnu"), choix)
        choix = InternatVoeux.retirer(choix, "c1")
        XCTAssertEqual(choix, ["c3", "c2"])
        XCTAssertEqual(InternatVoeux.proposables(v, choix).map(\.eleveId), ["c1", "c4"])
        XCTAssertEqual(InternatVoeux.ligneChoix(v, "c3", 1), "1. Noé Petit")
        XCTAssertEqual(InternatVoeux.resume(v, choix), "Vœux : 1. Noé Petit ; 2. Inès Martin")
        XCTAssertEqual(InternatVoeux.resume(v, []), "Aucun vœu pour le moment.")
        XCTAssertTrue(InternatVoeux.modifie(v, []))
    }

    func testLeModuleSeMontreAuxFamillesSeulement() {
        XCTAssertTrue(Capacites.espace(me: me("parent"), droits: []).contient(.internatVoeux))
        XCTAssertFalse(Capacites.espace(me: me("eleve", eleve: "el1"), droits: []).contient(.internatVoeux))
        XCTAssertFalse(Capacites.espace(me: me("direction"), droits: [Droit(action: "internat.lire", portee: "etablissement")]).contient(.internatVoeux))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: []).contient(.internatVoeux))
    }

    func testFixturesDuContratDecodeesParLeVraiClient() async throws {
        try await ContratModule.verifier("internat_voeux", cas: [
            "annees": { _ = try await $0.anneesVoeuxFamille() },
            "voeux": { _ = try await $0.voeuxFamille("a1", "e1") },
            "saisir": { _ = try await $0.saisirVoeuxFamille(VoeuxFamilleSaisie(anneeId: "a1", eleveId: "e1", avec: ["c2", "c1"])) },
        ])
    }
}
