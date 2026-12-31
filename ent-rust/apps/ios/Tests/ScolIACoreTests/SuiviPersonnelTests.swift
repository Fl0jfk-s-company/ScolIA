import XCTest
@testable import ScolIACore

/// Suivi côté personnel (socle 36, SO10 mobile), miroir de `SuiviPersonnelTest.kt`.
final class SuiviPersonnelTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func me(_ role: String) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: nil, passkeyCount: 1, portee: "complete")
    }

    func testModulePourLePersonnelQuiAUnDroit() {
        let droits = [Droit(action: "suivi.preoccupation.signaler", portee: "etablissement")]
        XCTAssertTrue(Capacites.espace(me: me("prof"), droits: droits).contient(.suiviPersonnel))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: []).contient(.suiviPersonnel))
        XCTAssertFalse(Capacites.espace(me: me("parent"), droits: droits).contient(.suiviPersonnel))
    }

    func testControlesDuSignalementEtDeLaReponse() {
        XCTAssertEqual(SuiviPersonnel.erreurSignalement(eleveChoisi: false, texte: "x"), "Choisis l'élève concerné.")
        XCTAssertEqual(SuiviPersonnel.erreurSignalement(eleveChoisi: true, texte: "  "), "Décris ce qui t'inquiète.")
        XCTAssertEqual(SuiviPersonnel.erreurSignalement(eleveChoisi: true, texte: String(repeating: "a", count: 20_001)), "Le texte est trop long.")
        XCTAssertNil(SuiviPersonnel.erreurSignalement(eleveChoisi: true, texte: "Il pleure."))
        XCTAssertNil(SuiviPersonnel.erreurReponse("Passe me voir."))
        XCTAssertEqual(SuiviPersonnel.erreurReponse(" "), "Écris ta réponse.")
        XCTAssertEqual(SuiviPersonnel.erreurOrientation("sans_suite", motif: nil), "Choisis un motif.")
        XCTAssertNil(SuiviPersonnel.erreurOrientation("psy", motif: nil))
        XCTAssertNil(SuiviPersonnel.corpsOrientation("psy", motif: "autre").motifCode)
        XCTAssertEqual(SuiviPersonnel.corpsOrientation("sans_suite", motif: "autre").motifCode, "autre")
        let c = SuiviPersonnel.corpsSignalement(eleveId: "e1", origine: "direct", cercle: "psy", danger: false, texte: "  Texte ")
        XCTAssertEqual(c.texte, "Texte")
        XCTAssertTrue(SuiviPersonnel.intention(c).hasPrefix("suivi-signalement:e1:psy:false:"))
    }

    func testOrdreDesFilesEtStatuts() {
        let a = LigneDemande(id: "a", eleveId: "e1", typeActuel: "psy", le: "2026-12-10T09:00:00Z")
        let b = LigneDemande(id: "b", eleveId: "e2", typeActuel: "cpe", pourCamarade: true, le: "2026-12-09T09:00:00Z", priseLe: "2026-12-09T10:00:00Z")
        let c = LigneDemande(id: "c", eleveId: "e3", typeActuel: "social", le: "2026-12-08T09:00:00Z", clotureeLe: "2026-12-09T12:00:00Z")
        XCTAssertEqual(SuiviPersonnel.ordonnerDemandes([c, b, a]).map(\.id), ["a", "b", "c"])
        XCTAssertEqual(SuiviPersonnel.statutDemande(a), "À prendre")
        XCTAssertEqual(SuiviPersonnel.statutDemande(b), "Prise le 09/12/2026 à 11:00")
        XCTAssertEqual(SuiviPersonnel.statutDemande(c), "Terminée")
        XCTAssertEqual(SuiviPersonnel.titreDemande(b), "Vie scolaire · pour un camarade")
        let p1 = LignePreoccupation(id: "p1", eleveId: "e1", origine: "direct", destinataireCercle: "psy", le: "2026-12-01T08:00:00Z")
        let p2 = LignePreoccupation(id: "p2", eleveId: "e2", origine: "appel", destinataireCercle: "protection", dangerImmediat: true, le: "2026-12-11T08:00:00Z")
        let p3 = LignePreoccupation(id: "p3", eleveId: "e3", origine: "message", destinataireCercle: "social", le: "2026-12-02T08:00:00Z", orientationCode: "veille")
        XCTAssertEqual(SuiviPersonnel.ordonnerPreoccupations([p3, p1, p2]).map(\.id), ["p2", "p1", "p3"])
        XCTAssertTrue(SuiviPersonnel.titrePreoccupation(p2).hasPrefix("DANGER IMMÉDIAT"))
        XCTAssertEqual(SuiviPersonnel.statutPreoccupation(p3), "Orientée : Cellule de veille")
    }

    func testAgendaEtEtatsPossibles() {
        let r = RdvAgenda(id: "r1", eleveId: "e1", debut: "2026-12-17T10:00:00Z", fin: "2026-12-17T10:30:00Z", etat: "confirme")
        XCTAssertEqual(SuiviPersonnel.libelleRdv(r), "17/12/2026 à 11:00 : confirmé")
        XCTAssertEqual(SuiviPersonnel.etatsPossibles(r).map(\.code), ["tenu", "absent", "annule"])
        let proposé = RdvAgenda(id: "r2", eleveId: "e1", debut: r.debut, fin: r.fin, etat: "propose")
        XCTAssertEqual(SuiviPersonnel.etatsPossibles(proposé).map(\.code), ["annule"])
        XCTAssertTrue(SuiviPersonnel.etatsPossibles(RdvAgenda(id: "r3", eleveId: "e1", debut: r.debut, fin: r.fin, etat: "tenu")).isEmpty)
    }

    func testAppelsAuServeur() async throws {
        let s = FauxServeur([
            "POST /suivi/preoccupations": (201, #"{"id":"p9"}"#),
            "GET /suivi/demandes/file?ouvertes=true": (200, #"[{"id":"d1","eleve_id":"e1","type_actuel":"psy","pour_camarade":false,"le":"2026-12-10T09:00:00Z","prise_le":null,"cloturee_le":null}]"#),
            "GET /suivi/demandes/d1": (200, #"{"ligne":{"id":"d1","eleve_id":"e1","type_actuel":"psy","pour_camarade":false,"le":"2026-12-10T09:00:00Z"},"message":"Bonjour","reponses":[]}"#),
            "POST /suivi/demandes/d1/prise": (204, ""),
            "POST /suivi/demandes/d1/reponse": (204, ""),
            "POST /suivi/demandes/d1/cloture": (204, ""),
            "GET /suivi/rdv/agenda": (200, #"[{"id":"r1","eleve_id":"e1","demande_id":null,"debut":"2026-12-17T10:00:00Z","fin":"2026-12-17T10:30:00Z","etat":"confirme"}]"#),
            "POST /suivi/rdv/r1/etat": (204, ""),
            "POST /suivi/preoccupations/p1/orientation": (200, #"{"dossier_id":null}"#),
        ])
        let c = client(s)
        let cree = try await c.signalerPreoccupation(SuiviPersonnel.corpsSignalement(eleveId: "e1", origine: "direct", cercle: "psy", danger: true, texte: "Texte"), cle: "k1")
        XCTAssertEqual(cree.id, "p9")
        let file = try await c.demandesAtraiter()
        XCTAssertEqual(file.first?.id, "d1")
        let detail = try await c.lireDemande("d1")
        XCTAssertEqual(detail.message, "Bonjour")
        try await c.prendreDemande("d1", cle: "k2")
        try await c.repondreDemande("d1", texte: "Passe me voir", cle: "k3")
        try await c.cloturerDemande("d1", cle: "k4")
        let agenda = try await c.agendaSuivi()
        XCTAssertEqual(agenda.first?.id, "r1")
        try await c.etatRdvSuivi("r1", etat: "tenu", cle: "k5")
        let o = try await c.orienterPreoccupation("p1", SuiviPersonnel.corpsOrientation("psy", motif: nil), cle: "k6")
        XCTAssertNil(o.dossierId)
        let j0 = try JSONSerialization.jsonObject(with: s.recues[0].corps!) as! [String: Any]
        XCTAssertEqual(j0["danger_immediat"] as? Bool, true)
    }

    func testBilletEtValidationIp() {
        let r = RdvAgenda(id: "r", eleveId: "e", debut: "2027-01-04T10:00:00Z", fin: "2027-01-04T10:30:00Z", etat: "confirme")
        XCTAssertTrue(SuiviPersonnel.billetPossible(r))
        XCTAssertFalse(SuiviPersonnel.billetPossible(RdvAgenda(id: "r", eleveId: "e", debut: r.debut, fin: r.fin, etat: "propose")))
        let d = DossierIp(id: "d", eleveId: "e", nature: "ip", etat: "ouvert", versions: 1, derniereValidee: false)
        let clos = DossierIp(id: "c", eleveId: "e", nature: "ip", etat: "close", versions: 1, derniereValidee: false)
        let vu = DossierIp(id: "v", eleveId: "e", nature: "ip", etat: "ouvert", versions: 1, derniereValidee: true)
        XCTAssertEqual(SuiviPersonnel.aValider([d, clos, vu]).map(\.id), ["d"])
    }
}
