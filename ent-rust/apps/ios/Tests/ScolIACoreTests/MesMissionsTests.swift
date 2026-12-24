import XCTest
@testable import ScolIACore

/// Mes missions et pouvoirs de signature mobile (socle 6, P4 et P6) : miroir de `MesMissionsTest.kt`.
final class MesMissionsTests: XCTestCase {
    func me(_ role: String, eleve: String? = nil) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: eleve, passkeyCount: 1, portee: "complete")
    }

    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, appli: "ios/1.0.0 (build 1)")
    }

    func testLesMissionsEtLesPouvoirsSeLisentSurSoi() async throws {
        let s = FauxServeur([
            "GET /personnels/moi/missions": (200, #"""
            [{"id":"m1","type_code":"referent","type_libelle":"Référent","agent":"X","du":"2025-09-01","au":"2026-06-30","origine":"nomination","perimetres":[{"nature":"eleves","cible_id":null,"discipline_code":null}],"annulee":false,"active":false,"droits_appliques":true},
             {"id":"m2","type_code":"professeur_principal","type_libelle":"Professeur principal","agent":"X","du":"2026-09-01","au":null,"origine":"nomination","perimetres":[{"nature":"groupe","discipline_code":null},{"nature":"groupe","discipline_code":null}],"annulee":false,"active":true,"droits_appliques":true},
             {"id":"m3","type_code":"tuteur","type_libelle":"Tuteur","agent":"X","du":"2026-10-01","au":null,"origine":"nomination","perimetres":[],"annulee":true,"active":false,"droits_appliques":false}]
            """#),
            "GET /personnels/moi/signature": (200, #"""
            [{"id":"h1","agent_id":"a","documents":["certificat_scolarite"],"du":"2026-01-01","au":null,"origine":"habilitation","formule":null,"revoquee":true,"active":false},
             {"id":"h2","agent_id":"a","documents":["*"],"du":"2026-12-01","au":"2027-01-31","origine":"interim","formule":"Par intérim","revoquee":false,"active":true}]
            """#),
        ])
        let c = client(s)
        let m = MesMissions.triMissions(try await c.mesMissions())
        // L'annulée disparaît ; l'active passe avant la terminée.
        XCTAssertEqual(m.map(\.id), ["m2", "m1"])
        XCTAssertEqual(MesMissions.etatMission(m[0]), "En cours")
        XCTAssertEqual(MesMissions.etatMission(m[1]), "Terminée ou à venir")
        XCTAssertEqual(MesMissions.ligneMission(m[0]), "depuis le 01/09/2026 · Groupe")
        XCTAssertEqual(MesMissions.ligneMission(m[1]), "du 01/09/2025 au 30/06/2026 · Élèves")
        let p = MesMissions.triPouvoirs(try await c.mesPouvoirsSignature())
        XCTAssertEqual(p.map(\.id), ["h2", "h1"])
        XCTAssertEqual(MesMissions.origineSignature(p[0].origine), "Intérim")
        XCTAssertEqual(MesMissions.documents(p[0]), "Tous les documents")
        XCTAssertEqual(MesMissions.etatPouvoir(p[0]), "Valide aujourd'hui")
        XCTAssertEqual(MesMissions.etatPouvoir(p[1]), "Révoqué")
        XCTAssertEqual(MesMissions.documents(p[1]), "certificat scolarite")
        XCTAssertEqual(s.recues.map(\.methode), ["GET", "GET"])
    }

    func testLesLibellesDePerimetreEtDePeriode() {
        XCTAssertEqual(MesMissions.libellePerimetre(PerimetreMission(nature: "discipline", disciplineCode: "maths")), "Discipline (maths)")
        XCTAssertEqual(MesMissions.libellePerimetre(PerimetreMission(nature: "niveau_scolaire")), "Niveau scolaire")
        XCTAssertEqual(MesMissions.periode("2026-09-01", "2027-07-04"), "du 01/09/2026 au 04/07/2027")
        XCTAssertEqual(MesMissions.documents(PouvoirSignature(id: "h", du: "2026-01-01")), "Aucun document")
        XCTAssertEqual(MesMissions.etatPouvoir(PouvoirSignature(id: "h", documents: ["x"], du: "2026-01-01")), "Non valide aujourd'hui")
    }

    func testLesMissionsSeMontrentAuPersonnelSeulement() {
        XCTAssertTrue(Capacites.espace(me: me("prof"), droits: [Droit(action: "notes.saisir", portee: "mes_classes")]).contient(.mesMissions))
        XCTAssertTrue(Capacites.espace(me: me("direction"), droits: [Droit(action: "periodes.verrouiller", portee: "etablissement")]).contient(.mesMissions))
        // Sans droit, le personnel n'a que le socle.
        XCTAssertFalse(Capacites.espace(me: me("secretariat"), droits: []).contient(.mesMissions))
        XCTAssertFalse(Capacites.espace(me: me("parent"), droits: [Droit(action: "x.y", portee: "etablissement")]).contient(.mesMissions))
        XCTAssertFalse(Capacites.espace(me: me("eleve", eleve: "el1"), droits: [Droit(action: "x.y", portee: "etablissement")]).contient(.mesMissions))
        XCTAssertEqual(MesMissions.prefixeChemins, "/personnels/moi/")
    }

    func testFixturesDuContratDecodeesParLeVraiClient() async throws {
        try await ContratModule.verifier("mes_missions", cas: [
            "missions": { _ = try await $0.mesMissions() },
            "pouvoirs_signature": { _ = try await $0.mesPouvoirsSignature() },
        ])
    }
}
