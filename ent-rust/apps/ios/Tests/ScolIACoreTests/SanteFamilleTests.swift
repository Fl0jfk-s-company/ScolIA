import XCTest
@testable import ScolIACore

/// « Famille et remise » (socle 34, S2b) : miroir de `SanteFamilleTest.kt`.
final class SanteFamilleTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, appli: "ios/1.0.0 (build 1)")
    }

    func corps(_ s: FauxServeur) -> String { String(data: s.recues.last?.corps ?? Data(), encoding: .utf8) ?? "" }

    private let vue = #"""
    {"mouvement_id":"m1","eleve_id":"e1","majeur":false,"interne_ce_soir":true,"confidentiel":false,
     "joignables":[{"personne_id":"p1","nom":"Durand Anne","relation":"mère","titulaire":true,"telephone":"06 01 02 03 04","telephone_2":null,"peut_recuperer":true},
       {"personne_id":"p2","nom":"Petit Luc","relation":"voisin","titulaire":false,"telephone":null,"telephone_2":"02 35 00 00 00","peut_recuperer":false}],
     "interdites":[{"personne_id":"p3","nom":"Durand Max"}],"interdiction_non_nominative":false,
     "appels":[{"personne_id":"p1","resultat":"messagerie","appele_le":"2026-12-05T09:20:00Z"}],"rappel_demande":false,
     "presentations_refusees":0,"remise":null,"consigne":null}
    """#

    private func famille(majeur: Bool = false, confidentiel: Bool = false, interne: Bool = false, peut: Bool = true) -> FamilleSante {
        FamilleSante(mouvementId: "m1", eleveId: "e1", majeur: majeur, interneCeSoir: interne, confidentiel: confidentiel,
                     joignables: [JoignableSante(personneId: "p1", nom: "Anne", telephone: "06", peutRecuperer: peut)])
    }

    func testLaFicheSeDecodeEtLesNumerosSontComposables() async throws {
        let s = FauxServeur(["GET /sante/mouvements/m1/famille": (200, vue)])
        let f = try await client(s).familleSante("m1")
        XCTAssertEqual(FamilleRemise.numeros(f.joignables[0]), ["06 01 02 03 04"])
        XCTAssertEqual(FamilleRemise.numeros(f.joignables[1]), ["02 35 00 00 00"])
        XCTAssertEqual(f.interdites.map(\.nom), ["Durand Max"])
        XCTAssertEqual(FamilleRemise.modes(f), ["famille", "transport_famille", "internat"])
    }

    func testLesEcrituresEnvoientLesBonsCorps() async throws {
        let s = FauxServeur([
            "POST /sante/mouvements/m1/famille/appels": (200, vue),
            "POST /sante/mouvements/m1/famille/information": (200, #"{"nouvelle":true}"#),
            "POST /sante/mouvements/m1/remise": (200, #"{"id":"m1","eleve_id":"e1","issue":"domicile"}"#),
            "POST /sante/mouvements/m1/remise/refus": (201, #"{"id":"r1","consigne":"Appelez la direction."}"#),
        ])
        let c = client(s)
        _ = try await c.noterAppelFamille("m1", AppelFamilleBody(personneId: "p1", resultat: "joint"), cle: "k1")
        XCTAssertTrue(corps(s).contains(#""personne_id":"p1""#))
        XCTAssertTrue(corps(s).contains(#""accord_majeur":false"#))
        let info = try await c.informerFamille("m1", AccordMajeurBody(), cle: "k2")
        XCTAssertTrue(info.nouvelle)
        let m = try await c.remettreEleveSante("m1", FamilleRemise.corpsRemise("famille", "p1", true, false), cle: "k3")
        XCTAssertEqual(m.issue, "domicile")
        XCTAssertTrue(corps(s).contains(#""preuve":"remis_a""#))
        XCTAssertTrue(corps(s).contains(#""piece_controlee":true"#))
        let r = try await c.refuserPresentation("m1", PresentationBody(cause: "inconnue"), cle: "k4")
        XCTAssertEqual(r.id, "r1")
        XCTAssertFalse(corps(s).contains("personne_id"))
    }

    func testMajeurEtConfidentielBornentLeContact() {
        XCTAssertTrue(FamilleRemise.contactPermis(famille(), false))
        XCTAssertFalse(FamilleRemise.contactPermis(famille(majeur: true), false))
        XCTAssertTrue(FamilleRemise.contactPermis(famille(majeur: true), true))
        XCTAssertFalse(FamilleRemise.contactPermis(famille(confidentiel: true), true))
        XCTAssertFalse(FamilleRemise.avisPermis(famille(majeur: true)))
    }

    func testLaRemiseExigePersonnePieceEtAccord() {
        XCTAssertNotNil(FamilleRemise.erreurRemise(famille(), "famille", nil, true, false))
        XCTAssertNotNil(FamilleRemise.erreurRemise(famille(), "famille", "p1", false, false))
        XCTAssertNil(FamilleRemise.erreurRemise(famille(), "famille", "p1", true, false))
        XCTAssertNotNil(FamilleRemise.erreurRemise(famille(majeur: true), "famille", "p1", true, false))
        XCTAssertNil(FamilleRemise.erreurRemise(famille(majeur: true), "majeur_seul", nil, false, false))
        XCTAssertNil(FamilleRemise.erreurRemise(famille(interne: true), "internat", nil, false, false))
        XCTAssertTrue(FamilleRemise.modes(famille(peut: false)).isEmpty)
        XCTAssertEqual(FamilleRemise.corpsRemise("internat", "p1", true, true), RemiseSanteBody(mode: "internat"))
    }

    func testFixturesDuContratDecodeesParLeVraiClient() async throws {
        try await ContratModule.verifier("sante_famille", cas: [
            "famille": { _ = try await $0.familleSante("m1") },
            "appel": { _ = try await $0.noterAppelFamille("m1", AppelFamilleBody(personneId: "00000000-0000-0000-0000-000000000201", resultat: "joint"), cle: "k") },
            "rappel": { _ = try await $0.demanderRappelFamille("m1", AccordMajeurBody(), cle: "k") },
            "information": { _ = try await $0.informerFamille("m1", AccordMajeurBody(), cle: "k") },
            "remise": { _ = try await $0.remettreEleveSante("m1", FamilleRemise.corpsRemise("famille", "00000000-0000-0000-0000-000000000201", true, false), cle: "k") },
            "refus": { _ = try await $0.refuserPresentation("m1", PresentationBody(cause: "inconnue"), cle: "k") },
        ])
    }
}
