import XCTest
@testable import ScolIACore

/// Socle N1 (demandes) et ST1 (périodes de stage) sur mobile, miroir de `DemandesTest.kt`.
final class DemandesTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func me(_ role: String) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: nil, passkeyCount: 1, portee: "complete")
    }

    func d(_ statut: String, _ objet: String? = "Objet") -> DemandeGuichet {
        DemandeGuichet(id: "1", numero: "DEM-1", natureCode: "n", statut: statut, objet: objet, deposeLe: "2027-03-08T09:30:00Z", version: 2)
    }

    func f(_ statut: String = "deposee", urgence: String = "normale", prise: Bool = false, conf: String = "C0") -> DemandeFile {
        DemandeFile(id: "1", numero: "DEM-1", natureCode: "n", statut: statut, confidentialite: conf, urgence: urgence, objet: "Objet", deposeLe: "2027-03-08T09:30:00Z", prise: prise, version: 1)
    }

    func nature(_ formulaire: String? = nil, eleve: Bool = false) -> NatureGuichet {
        NatureGuichet(code: "n", libelle: "Attestation", eleveRequis: eleve, messageAccueil: "Sous deux jours.", delaiTraitementJours: 2, formulaire: formulaire)
    }

    func testModulesSelonLesDroits() {
        let deposer = Capacites.espace(me: me("prof"), droits: [Droit(action: "demandes.deposer", portee: "etablissement")])
        XCTAssertTrue(deposer.contient(.demandes))
        XCTAssertFalse(deposer.contient(.demandesAValider))
        XCTAssertTrue(Capacites.espace(me: me("direction"), droits: [Droit(action: "demandes.hse.decider", portee: "etablissement")]).contient(.demandesAValider))
        XCTAssertTrue(Capacites.espace(me: me("direction"), droits: [Droit(action: "demandes.repro.valider", portee: "etablissement")]).contient(.demandesAValider))
        XCTAssertTrue(Capacites.espace(me: me("prof"), droits: [Droit(action: "stages.lire", portee: "etablissement")]).contient(.stages))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: [Droit(action: "stages.lire", portee: "mes_classes")]).contient(.stages))
        XCTAssertFalse(Capacites.espace(me: me("eleve"), droits: [Droit(action: "demandes.deposer", portee: "etablissement")]).contient(.demandes))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: []).contient(.stages))
    }

    func testMesDemandesOrdreEtGestes() {
        XCTAssertEqual(Demandes.ordonner([d("close"), d("deposee"), d("en_attente_demandeur")]).map(\.statut), ["en_attente_demandeur", "deposee", "close"])
        XCTAssertEqual(Demandes.titre(d("prise")), "DEM-1 · Objet")
        XCTAssertEqual(Demandes.titre(d("prise", nil)), "DEM-1 · Sans objet")
        XCTAssertEqual(Demandes.detail(d("prise")), "Prise en charge · déposée le 08/03/2027")
        XCTAssertTrue(Demandes.annulable(d("deposee")))
        XCTAssertFalse(Demandes.annulable(d("en_attente_demandeur")))
        XCTAssertFalse(Demandes.annulable(d("prise")))
        XCTAssertFalse(Demandes.annulable(d("close")))
    }

    func testDepotAuGuichet() {
        let g = GuichetDemandes(natures: [nature(), nature("/web/demandes/hse"), nature(eleve: true)])
        XCTAssertEqual(Demandes.nomsDeposables(g).count, 1)
        XCTAssertEqual(Demandes.surLeWeb(g).count, 2)
        XCTAssertEqual(Demandes.descriptionNature(nature()), "Sous deux jours. Délai habituel : 2 jour(s).")
        XCTAssertEqual(Demandes.corps(nature: nature(), objet: " Attestation ", texte: " Pour la CAF "), DepotDemandeBody(natureCode: "n", objet: "Attestation", texte: "Pour la CAF"))
        XCTAssertNil(Demandes.corps(nature: nature(), objet: "x", texte: " ")?.texte)
        XCTAssertNil(Demandes.corps(nature: nil, objet: "x", texte: ""))
        XCTAssertNil(Demandes.corps(nature: nature(), objet: " ", texte: ""))
        XCTAssertNil(Demandes.corps(nature: nature("/web/x"), objet: "x", texte: ""))
        XCTAssertNil(Demandes.corps(nature: nature(eleve: true), objet: "x", texte: ""))
        XCTAssertNil(Demandes.corps(nature: nature(), objet: String(repeating: "o", count: 201), texte: ""))
    }

    func testMaFilePrioritesEtPrise() {
        let l = Demandes.ordonnerFile([f(prise: true), f(), f(urgence: "haute"), f(urgence: "securite")])
        XCTAssertEqual(l.map(\.urgence), ["securite", "haute", "normale", "normale"])
        XCTAssertTrue(Demandes.prenable(f()))
        XCTAssertFalse(Demandes.prenable(f(prise: true)))
        XCTAssertFalse(Demandes.prenable(f("close")))
        XCTAssertEqual(Demandes.detailFile(f(urgence: "securite", conf: "C2")), "Déposée · SÉCURITÉ · confidentiel · à prendre · 08/03/2027")
    }

    func testHseDureesEtDecisions() throws {
        XCTAssertEqual(DemandesAValider.duree(6), "1 h 30")
        XCTAssertEqual(DemandesAValider.duree(8), "2 h")
        XCTAssertEqual(DemandesAValider.duree(3), "45 min")
        XCTAssertEqual(DemandesAValider.quartsDepuisHeures("1,5"), 6)
        XCTAssertEqual(DemandesAValider.quartsDepuisHeures("0.25"), 1)
        XCTAssertNil(DemandesAValider.quartsDepuisHeures("0,1"))
        XCTAssertNil(DemandesAValider.quartsDepuisHeures("0"))
        XCTAssertNil(DemandesAValider.quartsDepuisHeures("x"))
        let l = LigneHse(demandeId: "1", numero: "DEM-9", statut: "en_validation", motif: "Remplacement", volumeDemandeQuarts: 8, periodeAu: "2027-03-31")
        XCTAssertEqual(DemandesAValider.titreHse(l), "DEM-9 · Remplacement")
        XCTAssertEqual(DemandesAValider.detailHse(l), "Demandé : 2 h · jusqu'au 31/03/2027")
        let e = EnveloppeHse(saisie: true, totalQuarts: 400, engageQuarts: 120, faitQuarts: 60, restantQuarts: 5)
        XCTAssertTrue(DemandesAValider.depasse(l, e))
        XCTAssertFalse(DemandesAValider.depasse(l, EnveloppeHse(saisie: true, totalQuarts: 400, engageQuarts: 120, faitQuarts: 60, restantQuarts: 280)))
        XCTAssertFalse(DemandesAValider.depasse(l, EnveloppeHse(saisie: false)))
        XCTAssertEqual(DemandesAValider.resumeEnveloppe(e), "Enveloppe : 100 h · engagé 30 h · restant 1 h 15")
        XCTAssertEqual(DemandesAValider.decision(code: "accordee", version: 3, motifCode: nil, volume: "", depasse: false, volumeDemande: 8)?.decision, "accordee")
        XCTAssertNil(DemandesAValider.decision(code: "accordee", version: 3, motifCode: nil, volume: "", depasse: true, volumeDemande: 8, motifDepassement: " "))
        let dep = try XCTUnwrap(DemandesAValider.decision(code: "accordee", version: 3, motifCode: nil, volume: "", depasse: true, volumeDemande: 8, motifDepassement: "Remplacement urgent"))
        XCTAssertTrue(dep.confirmerDepassement)
        XCTAssertEqual(dep.motifDepassement, "Remplacement urgent")
        XCTAssertNil(dep.motif)
        XCTAssertNil(DemandesAValider.decision(code: "refusee", version: 3, motifCode: nil, volume: "", depasse: false, volumeDemande: 8))
        XCTAssertEqual(DemandesAValider.decision(code: "refusee", version: 3, motifCode: "budget", volume: "", depasse: true, volumeDemande: 8)?.motif, "budget")
        XCTAssertNil(DemandesAValider.decision(code: "refusee", version: 3, motifCode: "Hors budget", volume: "", depasse: false, volumeDemande: 8))
        XCTAssertEqual(DemandesAValider.decision(code: "refusee", version: 3, motifCode: "budget", volume: "", depasse: false, volumeDemande: 8)?.motif, "budget")
        XCTAssertEqual(DemandesAValider.decision(code: "accordee_partiellement", version: 3, motifCode: "volume_excessif", volume: "1", depasse: false, volumeDemande: 8)?.volumeQuarts, 4)
        XCTAssertNil(DemandesAValider.decision(code: "accordee_partiellement", version: 3, motifCode: "volume_excessif", volume: "2", depasse: false, volumeDemande: 8))
        XCTAssertNil(DemandesAValider.decision(code: "accordee_partiellement", version: 3, motifCode: nil, volume: "1", depasse: false, volumeDemande: 8))
        // Accord partiel : le dépassement se juge sur le volume accordé.
        let serre = EnveloppeHse(saisie: true, totalQuarts: 400, engageQuarts: 120, faitQuarts: 60, restantQuarts: 4)
        XCTAssertFalse(DemandesAValider.depasse(l, serre, volumeAccordeQuarts: 4))
        XCTAssertTrue(DemandesAValider.depasse(l, serre, volumeAccordeQuarts: 5))
        XCTAssertEqual(DemandesAValider.libelleMotif("budget"), "Budget")
        XCTAssertFalse(DemandesAValider.noteCopies("", accepter: false))
        XCTAssertTrue(DemandesAValider.noteCopies("", accepter: true))
        XCTAssertFalse(DemandesAValider.noteCopies(String(repeating: "x", count: 301), accepter: true))
    }

    func testCopiesEtPeriodesDeStage() {
        let c = LigneCopies(demandeId: "1", numero: "DEM-7", etat: "a_valider", format: "A4", couleur: true, rectoVerso: true, copiesTotal: 120, exemplairesTotal: 30, pourLe: "2027-03-12", avertissementDelai: true, demandeurNom: "Martin Claire")
        XCTAssertEqual(DemandesAValider.titreCopies(c), "DEM-7 · Martin Claire")
        XCTAssertEqual(DemandesAValider.detailCopies(c), "120 copie(s) A4 couleur · recto verso · pour le 12/03/2027 · délai court")
        XCTAssertEqual(DemandesAValider.libelleEtatCopies("a_valider"), "À valider")
        let p = PeriodeStage(id: "1", dispositifCode: "obs", libelle: "Observation 3e", du: "2027-02-01", au: "2027-02-05", etat: "publiee", publics: [PublicPeriodeStage(classeId: "c"), PublicPeriodeStage(classeId: "d")])
        XCTAssertEqual(PeriodesStage.detail(p), "Du 01/02/2027 au 05/02/2027 · collective · Publiée · 2 classe(s)")
        let ferme = PeriodeStage(id: "2", libelle: "x", du: "2026-01-01", au: "2026-01-05", etat: "fermee")
        let brouillon = PeriodeStage(id: "3", libelle: "y", du: "2027-05-01", au: "2027-05-05", etat: "brouillon")
        XCTAssertEqual(PeriodesStage.ordonner([ferme, brouillon, p]).map(\.etat), ["publiee", "brouillon", "fermee"])
    }

    func testRequetesEtCles() async throws {
        let etat = #"{"id":"1","numero":"DEM-1","statut":"annulee","version":3}"#
        let hse = #"{"decision":"accordee","volume_accorde_quarts":8,"seances_transmises":0,"depassement_enveloppe":false}"#
        let s = FauxServeur([
            "POST /demandes/1/annuler": (200, etat),
            "POST /demandes/1/prendre": (200, etat),
            "POST /demandes/hse/1/decider": (200, hse),
            "POST /demandes/copies/1/valider": (200, etat),
        ])
        let c = client(s)
        _ = try await c.annulerDemande("1", version: 2, cle: "k1")
        _ = try await c.prendreDemandeFile("1", version: 1, cle: "k2")
        _ = try await c.deciderHse("1", DecisionHseBody(decision: "refusee", motif: "Hors budget", version: 4), cle: "k3")
        _ = try await c.validerCopies("1", accepter: false, note: " Trop long ", cle: "k4")
        func corps(_ i: Int) -> String { String(data: s.recues[i].corps ?? Data(), encoding: .utf8) ?? "" }
        XCTAssertEqual(corps(0), #"{"version":2}"#)
        XCTAssertEqual(s.recues[0].entetes["Idempotency-Key"], "k1")
        XCTAssertEqual(corps(1), #"{"version":1}"#)
        XCTAssertTrue(corps(2).contains(#""decision":"refusee""#) && corps(2).contains(#""version":4"#))
        XCTAssertEqual(corps(3), #"{"accepter":false,"note":"Trop long"}"#)
        XCTAssertNotEqual(Demandes.intention("annuler", "1"), Demandes.intention("prendre", "1"))
    }

    func testFixturesDuContratDecodeesParLeVraiClient() async throws {
        let id = "00000000-0000-0000-0000-000000000001"
        try await ContratModule.verifier("demandes", cas: [
            "guichet": { _ = try await $0.guichetDemandes() },
            "mes_demandes": { _ = try await $0.mesDemandes() },
            "detail": { _ = try await $0.demandeDetail(id) },
            "file": { _ = try await $0.maFileDemandes() },
            "deposer": { _ = try await $0.deposerDemande(DepotDemandeBody(natureCode: "n", objet: "Objet")) },
            "annuler": { _ = try await $0.annulerDemande(id, version: 1) },
        ])
        try await ContratModule.verifier("demandes_a_valider", cas: [
            "hse": { _ = try await $0.hseADecider() },
            "enveloppe": { _ = try await $0.enveloppeHse() },
            "decider_hse": { _ = try await $0.deciderHse(id, DecisionHseBody(decision: "accordee", version: 1)) },
            "copies": { _ = try await $0.copiesAValider() },
            "valider_copies": { _ = try await $0.validerCopies(id, accepter: true, note: nil) },
        ])
        try await ContratModule.verifier("stages_periodes", cas: ["periodes": { _ = try await $0.periodesStage() }])
    }
}
