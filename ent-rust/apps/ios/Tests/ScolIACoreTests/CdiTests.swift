import XCTest
@testable import ScolIACore

/// CDI mobile (socle 45, BIB3) : miroir de `CdiTest.kt`.
final class CdiTests: XCTestCase {
    func me(_ role: String, eleve: String? = nil) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: eleve, passkeyCount: 1, portee: "complete")
    }

    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, appli: "ios/1.0.0 (build 1)")
    }

    func testMesPretsEtReservationsDecodentEtSeTrient() async throws {
        let s = FauxServeur(["GET /cdi/moi/prets": (200, #"""
        {"prets":[{"id":"p1","exemplaire_id":"x1","code_barres":"CDI1","titre":"Vendredi","ouvert_le":"2026-12-01T10:00:00Z","echeance":"2026-12-22","prolongations":0,"en_retard":false},
                  {"id":"p2","exemplaire_id":"x2","code_barres":"CDI2","titre":null,"ouvert_le":"2026-11-01T10:00:00Z","echeance":"2026-11-20","prolongations":1,"en_retard":true,"champ_futur":1}],
         "reservations":[{"id":"r1","notice_id":"n1","titre":"Dune","etat":"en_attente","rang":2,"expire_le":null},
                         {"id":"r2","notice_id":"n2","titre":"Emma","etat":"disponible","rang":null,"expire_le":"2026-12-24T00:00:00Z"}]}
        """#)])
        let m = try await client(s).mesPretsCdi()
        let tries = Cdi.pretsTries(m.prets)
        XCTAssertEqual(tries.first?.id, "p2")
        XCTAssertEqual(Cdi.libellePret(tries[0]), "Document (en retard)")
        XCTAssertEqual(Cdi.libelleEcheance(tries[0]), "à rendre le 20/11/2026 · prolongé 1 fois")
        XCTAssertEqual(Cdi.libelleReservation(m.reservations[0]), "En attente · rang 2")
        XCTAssertEqual(Cdi.libelleReservation(m.reservations[1]), "Disponible jusqu'au 24/12/2026")
    }

    func testLaFamilleNeVoitQueDesNombres() async throws {
        let s = FauxServeur(["GET /cdi/enfants/e1/prets": (200, #"{"en_cours":3,"en_retard":1,"prochaine_echeance":"2026-12-22"}"#)])
        let p = try await client(s).pretsEnfantCdi("e1")
        XCTAssertEqual(Cdi.libelleFamille(p), "3 prêts en cours, dont 1 en retard")
        XCTAssertEqual(Cdi.libelleFamille(PretsEnfantCdi()), "Aucun prêt en cours")
    }

    func testRechercheEtReservable() async throws {
        let s = FauxServeur(["GET /cdi/notices?q=le%20petit&limite=20": (200, #"""
        [{"id":"n1","nature":"livre","titre":"Le petit prince","auteurs":[{"autorite_id":"a","nom":"Saint-Exupéry","prenom":"Antoine","role":"auteur"}],"exemplaires":2,"disponibles":0,"etat":"actif"},
         {"id":"n2","titre":"Autre","exemplaires":1,"disponibles":1}]
        """#)])
        let l = try await client(s).chercherNoticesCdi("le petit")
        XCTAssertTrue(Cdi.reservable(l[0]))
        XCTAssertFalse(Cdi.reservable(l[1]))
        XCTAssertEqual(Cdi.libelleDisponibilite(l[0]), "Tout est sorti : tu peux réserver")
        XCTAssertEqual(Cdi.libelleDisponibilite(l[1]), "1 disponible sur 1")
    }

    func testProlongerReserverEtAnnuler() async throws {
        let s = FauxServeur([
            "POST /cdi/moi/prets/p1/prolongation": (200, #"{"id":"p1","exemplaire_id":"x1","code_barres":"CDI1","titre":"Vendredi","ouvert_le":"2026-12-01T10:00:00Z","echeance":"2027-01-05","prolongations":1,"en_retard":false}"#),
            "POST /cdi/moi/reservations": (200, #"{"id":"r9","notice_id":"n1","titre":"Dune","etat":"en_attente","rang":1,"expire_le":null}"#),
            "POST /cdi/moi/reservations/r9/annulation": (204, ""),
        ])
        let c = client(s)
        let p = try await c.prolongerPretCdi("p1", cle: "k1")
        XCTAssertEqual(p.echeance, "2027-01-05")
        let r = try await c.reserverNoticeCdi("n1", cle: "k2")
        XCTAssertEqual(r.id, "r9")
        try await c.annulerReservationCdi("r9", cle: "k3")
        XCTAssertEqual(s.recues.map { $0.entetes["Idempotency-Key"] }, ["k1", "k2", "k3"])
        XCTAssertEqual(String(data: s.recues[1].corps ?? Data(), encoding: .utf8), #"{"notice_id":"n1"}"#)
    }

    func testLeCdiSeMontreALEleveEtALaFamilleSeulement() {
        XCTAssertTrue(Capacites.espace(me: me("parent"), droits: []).contient(.cdi))
        XCTAssertTrue(Capacites.espace(me: me("eleve", eleve: "el1"), droits: []).contient(.cdi))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: []).contient(.cdi))
        XCTAssertEqual(Cdi.prefixeChemins, "/cdi/")
    }

    func testFixturesDuContratDecodeesParLeVraiClient() async throws {
        try await ContratModule.verifier("cdi", cas: [
            "mes_prets": { _ = try await $0.mesPretsCdi() },
            "prets_enfant": { _ = try await $0.pretsEnfantCdi("e1") },
            "notices": { _ = try await $0.chercherNoticesCdi("dune") },
        ])
    }
}

/// Gestes de la famille ajoutés au web (paquets 25 à 28) : miroir de `GestesFamilleTest` (Kotlin).
final class GestesFamilleTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, appli: "ios/1.0.0 (build 1)")
    }

    func testSignalerDemanderLesTitresEtAccuserAppellentLeServeur() async throws {
        let s = FauxServeur([
            "POST /accords/mes/signaler": (204, ""),
            "GET /cdi/enfants/e1/retards": (200, #"["Dune"]"#),
            "POST /cdi/enfants/e1/titres/demande": (204, ""),
            "POST /inclusion/mes-convocations/r1/accuse": (204, ""),
        ])
        let c = client(s)
        try await c.signalerAccord("image", eleveId: "e1", nature: "erreur", cle: "k1")
        let titres = try await c.titresEnRetardCdi("e1")
        XCTAssertEqual(titres, ["Dune"])
        try await c.demanderTitresCdi("e1", cle: "k2")
        try await c.accuserConvocation("r1", objet: "releve", cle: "k3")
        XCTAssertEqual(s.recues.count, 4)
        XCTAssertEqual(String(data: s.recues[0].corps ?? Data(), encoding: .utf8), #"{"eleve_id":"e1","nature":"erreur","objet_code":"image"}"#)
        XCTAssertEqual(String(data: s.recues[3].corps ?? Data(), encoding: .utf8), #"{"objet":"releve"}"#)
    }
}
