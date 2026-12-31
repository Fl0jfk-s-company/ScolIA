import XCTest
@testable import ScolIACore

/// Réinscription des familles (inscriptions, socle 3) : miroir de `ReinscriptionTest.kt`.
final class ReinscriptionTests: XCTestCase {
    func me(_ role: String) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: nil, passkeyCount: 1, portee: "complete")
    }

    func dossier(_ statut: String = "brouillon", actions: [String] = ["confirmer", "annoncer_depart"], echeance: String? = "2027-05-31") -> DossierReinscription {
        DossierReinscription(
            id: "d1", campagneLibelle: "Réinscription 2027-2028", statut: statut,
            eleve: EleveReinscription(nom: "Granger", prenom: "Hermione", regimeDemande: "demi_pension"),
            pieces: [
                PieceReinscription(code: "assurance", libelle: "Attestation d'assurance", obligatoire: true, statut: "attendue"),
                PieceReinscription(code: "photo", libelle: "Photo d'identité", obligatoire: true, statut: "refusee", motifRefus: "Photo floue"),
                PieceReinscription(code: "cantine", libelle: "Fiche cantine", obligatoire: false, statut: "attendue"),
                PieceReinscription(code: "livret", libelle: "Livret de famille", obligatoire: true, statut: "acceptee"),
            ],
            actions: actions, reference: "REI-2026-0042", echeanceFamille: echeance)
    }

    func testModulePourLaFamilleSeulement() {
        XCTAssertTrue(Capacites.espace(me: me("parent"), droits: []).contient(.reinscription))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: [Droit(action: "absences.lire", portee: "mes_classes")]).contient(.reinscription))
        XCTAssertFalse(Capacites.espace(me: me("eleve"), droits: []).contient(.reinscription))
    }

    func testTextesEnClair() {
        let d = dossier()
        XCTAssertEqual(Reinscription.titre(d), "Hermione Granger")
        XCTAssertEqual(Reinscription.detail(d), "Réinscription 2027-2028 · À confirmer · REI-2026-0042")
        XCTAssertEqual(Reinscription.echeance(d), "À confirmer avant le 31/05/2027")
        XCTAssertNil(Reinscription.echeance(dossier(echeance: nil)))
        XCTAssertEqual(Reinscription.piecesAttendues(d), ["Attestation d'assurance", "Photo d'identité (refusée : Photo floue)"])
        XCTAssertEqual(Reinscription.libelleStatut("validee"), "Réinscription validée")
        XCTAssertEqual(Reinscription.libelleStatut("non_reinscription_famille"), "Départ annoncé")
        XCTAssertEqual(Reinscription.libelleStatut("inconnu"), "En cours")
        XCTAssertEqual(Reinscription.libelleRegime("demi_pension"), "Demi-pensionnaire")
        XCTAssertEqual(Reinscription.libelleRegime(nil), "Non précisé")
    }

    func testGestesSelonLesActionsDuServeur() {
        XCTAssertTrue(Reinscription.peutConfirmer(dossier()))
        XCTAssertTrue(Reinscription.peutAnnoncerDepart(dossier()))
        XCTAssertFalse(Reinscription.peutConfirmer(dossier("validee", actions: [])))
        XCTAssertFalse(Reinscription.peutAnnoncerDepart(dossier("validee", actions: [])))
        XCTAssertTrue(Reinscription.peutAnnulerDepart(dossier("non_reinscription_famille", actions: ["annuler_depart"])))
        XCTAssertFalse(Reinscription.peutAnnulerDepart(dossier()))
        XCTAssertEqual(Reinscription.confirmation(dossier(), regime: "interne"), "Confirmer la réinscription de Hermione Granger en régime « Interne » ? L'établissement en sera informé.")
        XCTAssertEqual(Reinscription.confirmation(dossier(), regime: nil), "Confirmer la réinscription de Hermione Granger ? L'établissement en sera informé.")
        XCTAssertEqual(Reinscription.intentionConfirmer("d1", regime: nil), "reinscription-confirmer:d1:-")
    }

    func testSaisieDuDepartValideeAvantEnvoi() {
        XCTAssertNil(Reinscription.motif("   "))
        XCTAssertNil(Reinscription.motif(String(repeating: "x", count: 1001)))
        XCTAssertEqual(Reinscription.motif("  Déménagement "), "Déménagement")
        XCTAssertEqual(Reinscription.erreurMotif(" "), "Dites en quelques mots pourquoi.")
        XCTAssertNil(Reinscription.erreurMotif("Déménagement"))
        XCTAssertEqual(Reinscription.dateIso("05/07/2027"), "2027-07-05")
        XCTAssertNil(Reinscription.dateIso("31/02/2027"), "une date impossible est refusée")
        XCTAssertTrue(Reinscription.dateValide(""))
        XCTAssertFalse(Reinscription.dateValide("demain"))
        XCTAssertNotNil(Reinscription.erreurDate("demain"))
        XCTAssertEqual(Reinscription.corpsDepart(motif: "Déménagement", date: "05/07/2027"), CorpsDepart(motif: "Déménagement", dateDepart: "2027-07-05"))
        XCTAssertEqual(Reinscription.corpsDepart(motif: "Déménagement", date: ""), CorpsDepart(motif: "Déménagement", dateDepart: nil))
        XCTAssertNil(Reinscription.corpsDepart(motif: "", date: ""))
        XCTAssertNil(Reinscription.corpsDepart(motif: "Déménagement", date: "31/02/2027"))
        XCTAssertEqual(Reinscription.intentionDepart(CorpsDepart(motif: "Déménagement", dateDepart: "2027-07-05"), id: "d1"), "reinscription-depart:d1:2027-07-05|Déménagement")
    }

    func testRoutesAppeleesEtCorpsEnvoyes() async throws {
        let dossierJson = #"{"id":"d1","campagne_id":"c","campagne_libelle":"Réinscription 2027-2028","nature":"reinscription","statut":"deposee","eleve":{"nom":"Granger","prenom":"Hermione","regime_demande":"interne"},"eleve_id":"e1","responsables":[],"pieces":[],"suivi":[],"actions":["confirmer"],"etat":"deposee","reference":"REI-1"}"#
        let s = FauxServeur([
            "GET /inscriptions/famille/reinscriptions": (200, "[\(dossierJson)]"),
            "POST /inscriptions/famille/reinscriptions/d1/confirmer": (200, dossierJson),
            "POST /inscriptions/famille/reinscriptions/d1/depart": (200, dossierJson.replacingOccurrences(of: "deposee", with: "non_reinscription_famille")),
        ])
        let c = ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, appli: "ios/1.0.0 (build 1)")
        let l = try await c.reinscriptions()
        XCTAssertEqual(l.first?.id, "d1")
        _ = try await c.confirmerReinscription("d1", regime: "interne")
        _ = try await c.confirmerReinscription("d1", regime: nil)
        _ = try await c.annoncerDepart("d1", CorpsDepart(motif: "Déménagement"))
        let posts = s.recues.filter { $0.methode == "POST" }.map { String(decoding: $0.corps ?? Data(), as: UTF8.self) }
        XCTAssertEqual(posts[0], #"{"regime":"interne"}"#)
        XCTAssertEqual(posts[1], "{}", "sans régime, rien n'est envoyé : le serveur garde l'actuel")
        XCTAssertEqual(posts[2], #"{"motif":"Déménagement"}"#)
    }

    func testFixturesDuContratDecodeesParLeVraiClient() async throws {
        try await ContratModule.verifier("reinscription", cas: [
            "liste": { _ = try await $0.reinscriptions() },
            "confirmer": { _ = try await $0.confirmerReinscription("00000000-0000-0000-0000-000000000001", regime: "demi_pension") },
            "depart": { _ = try await $0.annoncerDepart("00000000-0000-0000-0000-000000000001", CorpsDepart(motif: "Déménagement", dateDepart: "2027-07-05")) },
            "pieces": { _ = try await $0.piecesReinscription("00000000-0000-0000-0000-000000000001") },
            "deposer": { _ = try await $0.deposerPieceReinscription("00000000-0000-0000-0000-000000000001", code: "assurance", DepotFichiers(fichiers: ["AQID"])) },
        ])
    }

    func testDepotDePieces() {
        let p = PieceADeposer(code: "assurance", statut: "refusee", motifRefus: "Illisible")
        XCTAssertEqual(Reinscription.etatPiece(p), "Refusée : Illisible")
        XCTAssertTrue(Reinscription.aDeposer(p))
        XCTAssertFalse(Reinscription.aDeposer(PieceADeposer(statut: "acceptee")))
        XCTAssertNil(Reinscription.corpsDepot([]))
        XCTAssertEqual(Reinscription.erreurPages(Array(repeating: Data([1]), count: 11)), "10 pages au plus.")
        XCTAssertEqual(Reinscription.corpsDepot([Data([1, 2, 3])])?.fichiers, ["AQID"])
    }
}
