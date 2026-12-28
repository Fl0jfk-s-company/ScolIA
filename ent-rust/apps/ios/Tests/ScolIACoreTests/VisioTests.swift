import XCTest
@testable import ScolIACore

/// « Aujourd'hui en visio » (socle 33, VI9) : miroir de `VisioTest.kt`, sur les fixtures `contrat/mobile/visio/`.
final class VisioTests: XCTestCase {
    let uuid = "00000000-0000-0000-0000-000000000001"

    func testAttenteEtPresentsSepares() {
        let l = [ParticipantSalle(personneId: "a", nom: "Paul", role: "hote", admis: true), ParticipantSalle(personneId: "b", nom: "Paul", role: "participant")]
        XCTAssertEqual(Visio.enAttente(l), [l[1]])
        XCTAssertEqual(Visio.presents(l), [l[0]])
        XCTAssertEqual(Visio.libelleParticipant(l[0]), "Paul (hôte)")
        XCTAssertTrue(Visio.estHote("cohote"))
        XCTAssertFalse(Visio.estHote(nil))
    }

    func testLaFamilleAttendueNommeLeRendezVous() {
        let s = SalleDuJour(contexte: "rdv", contexteId: "c1", debut: "", fin: "", hote: true)
        let c = CreneauEnseignant(creneauId: "c1", elevePrenom: "Lina", eleveNom: "Durand", responsableNom: "Paul Durand")
        XCTAssertEqual(Visio.libelle(s, [c]), "Paul Durand, au sujet de Lina Durand")
        XCTAssertEqual(Visio.avecQui(CreneauEnseignant(creneauId: "c1")), "Famille")
        XCTAssertEqual(Visio.libelle(s, []), "Rendez-vous")
    }

    func testUnRefusDitCeQuiEtaitDemande() {
        let e = ErreurApi.introuvable("introuvable")
        XCTAssertEqual(Visio.messageErreur(.appeler(conversationId: uuid), e), Visio.appelImpossible)
        XCTAssertEqual(Visio.messageErreur(.decrocher(appelId: uuid), e), Visio.appelIndisponible)
        XCTAssertEqual(Visio.messageErreur(.salle(contexte: "seance", id: uuid), e), Visio.salleIntrouvable)
    }

    func testAppelerDemandeLeDroit() {
        func me(_ role: String) -> Me { Me(userId: "u", email: "x", etablissementId: "e", role: role, passkeyCount: 1, portee: "complete") }
        let droit = [Droit(action: "visio.appeler", portee: "etablissement")]
        XCTAssertFalse(Capacites.espace(me: me("professeur"), droits: []).appelle)
        XCTAssertTrue(Capacites.espace(me: me("professeur"), droits: droit).appelle)
        XCTAssertFalse(Capacites.espace(me: me("parent"), droits: droit).appelle)
    }

    func testFixturesDuContratDecodeesParLeVraiClient() async throws {
        let id = uuid
        try await ContratModule.verifier("visio", cas: [
            "du_jour": { _ = try await $0.visioDuJour() },
            "entrants": { _ = try await $0.visioAppelsEntrants() },
            "entree_attente": { _ = try await $0.visioEntrer(.salle(contexte: "seance", id: id)) },
            "entree_admis": { _ = try await $0.visioEntrer(.salle(contexte: "seance", id: id)) },
            "etat": { _ = try await $0.visioEtat(id) },
            "creneaux_enseignant": { _ = try await $0.visioMesCreneaux() },
        ])
    }
}
