import XCTest
@testable import ScolIACore

/// Demandes d'emploi du temps : miroir de `DemandesEdtTest.kt`.
final class DemandesEdtTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func me(_ role: String) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: nil, passkeyCount: 1, portee: "complete")
    }

    func d(_ id: String, nature: String = "deplacement", etat: String = "en_attente_adjoint", demandeur: String = "moi",
           collegue: String? = nil, cree: String = "2026-12-24T09:00:00Z", jour: String? = "2027-01-12") -> DemandeEdt {
        DemandeEdt(id: id, nature: nature, demandeurUserId: demandeur, nouveauJour: jour, heureDebut: "10:00:00", heureFin: "11:00:00",
                   collegueUserId: collegue, etat: etat, creeLe: cree)
    }

    let liste = #"[{"id":"d1","nature":"deplacement","demandeur_user_id":"moi","nouveau_jour":"2027-01-12","heure_debut":"10:00:00","heure_fin":"11:00:00","etat":"en_attente_adjoint","cree_le":"2026-12-24T09:00:00Z","seance_id":"s1"}]"#

    func testLectureEtResume() async throws {
        let s = FauxServeur(["GET /edt/demandes": (200, liste)])
        let l = try await client(s).mesDemandesEdt()
        XCTAssertEqual(DemandesEdt.resume(l[0]), "Déplacement d'une séance : le 12/01/2027 de 10:00 à 11:00")
        XCTAssertEqual(DemandesEdt.libelleEtat(l[0].etat), "En attente de l'adjoint")
        XCTAssertEqual(DemandesEdt.resume(d("x", nature: "echange")), "Échange d'une séance avec celle d'un collègue")
        XCTAssertEqual(DemandesEdt.resume(d("x", nature: "salle")), "Changement de salle pour une séance")
        XCTAssertEqual(DemandesEdt.resume(d("x", nature: "rattrapage", jour: nil)), "Séance de rattrapage")
        XCTAssertEqual(DemandesEdt.libelleNature("autre"), "Demande")
        XCTAssertEqual(DemandesEdt.libelleEtat("autre"), "État inconnu")
    }

    func testTriEtGestesPermis() {
        let echange = d("e", nature: "echange", etat: "en_attente_collegue", demandeur: "autre", collegue: "moi", cree: "2026-12-20T09:00:00Z")
        let attente = d("a", cree: "2026-12-22T09:00:00Z")
        let recente = d("b", cree: "2026-12-25T09:00:00Z")
        let close = d("c", etat: "acceptee", cree: "2026-12-26T09:00:00Z")
        XCTAssertEqual(DemandesEdt.trier([close, attente, recente, echange], moi: "moi").map(\.id), ["e", "b", "a", "c"])
        XCTAssertTrue(DemandesEdt.peutRepondre(echange, moi: "moi"))
        XCTAssertFalse(DemandesEdt.peutRepondre(echange, moi: "autre"))
        XCTAssertTrue(DemandesEdt.peutAnnuler(attente, moi: "moi"))
        XCTAssertFalse(DemandesEdt.peutAnnuler(attente, moi: "autre"))
        XCTAssertFalse(DemandesEdt.peutAnnuler(close, moi: "moi"))
    }

    func testConflitsDecisionEtMotif() {
        XCTAssertEqual(DemandesEdt.libelleConflit(ConflitDemandeEdt(code: "lieu_occupe", dur: true, nombre: 1)), "Bloquant : la salle est déjà occupée")
        XCTAssertEqual(DemandesEdt.libelleConflit(ConflitDemandeEdt(code: "public_occupe", dur: false, nombre: 2)), "À vérifier : la classe ou le groupe a déjà un cours à ce moment (2 fois)")
        XCTAssertTrue(DemandesEdt.libelleConflit(ConflitDemandeEdt(code: "inconnu", dur: true)).contains("contrôle"))
        let acc = d("a", etat: "acceptee")
        XCTAssertEqual(DemandesEdt.libelleDecision(ResultatDemandeEdt(demande: acc, appliquee: true)), "Demande acceptée : l'emploi du temps est mis à jour.")
        XCTAssertEqual(DemandesEdt.libelleDecision(ResultatDemandeEdt(demande: acc, appliquee: false, conflits: [ConflitDemandeEdt(code: "lieu_occupe", dur: true)])), "Demande non appliquée : elle reste en attente.")
        XCTAssertTrue(DemandesEdt.libelleDecision(ResultatDemandeEdt(demande: d("r", etat: "refusee"))).hasPrefix("Demande refusée"))
        XCTAssertEqual(DemandesEdt.motifRefus("   ").erreur, DemandesEdt.motifRequis)
        XCTAssertNil(DemandesEdt.motifRefus("   ").motif)
        XCTAssertEqual(DemandesEdt.motifRefus("  trop tard \r\n").motif, "trop tard")
        XCTAssertNil(DemandesEdt.motifRefus(String(repeating: "x", count: 301)).motif)
    }

    func testEcrituresEnvoientLeBonCorps() async throws {
        let dem = #"{"id":"d1","nature":"echange","demandeur_user_id":"u","etat":"en_attente_adjoint","cree_le":"2026-12-24T09:00:00Z"}"#
        let s = FauxServeur([
            "POST /edt/demandes/d1/decision": (200, #"{"demande":\#(dem),"appliquee":true,"conflits":[]}"#),
            "POST /edt/demandes/d1/echange": (200, dem),
            "POST /edt/demandes/d1/annuler": (200, dem),
        ])
        let c = client(s)
        let r = try await c.deciderDemandeEdt("d1", accepte: false, motif: "trop tard", cle: "k1")
        XCTAssertTrue(r.appliquee)
        XCTAssertEqual(String(data: s.recues.last?.corps ?? Data(), encoding: .utf8), #"{"accepte":false,"motif":"trop tard"}"#)
        _ = try await c.deciderDemandeEdt("d1", accepte: true, cle: "k2")
        XCTAssertEqual(String(data: s.recues.last?.corps ?? Data(), encoding: .utf8), #"{"accepte":true}"#)
        _ = try await c.repondreEchangeEdt("d1", accepte: true, cle: "k3")
        XCTAssertEqual(String(data: s.recues.last?.corps ?? Data(), encoding: .utf8), #"{"accepte":true}"#)
        _ = try await c.annulerDemandeEdt("d1", cle: "k4")
        XCTAssertEqual(String(data: s.recues.last?.corps ?? Data(), encoding: .utf8), "{}")
        XCTAssertNotEqual(DemandesEdt.intentionDecision("d1", accepte: false, motif: "a"), DemandesEdt.intentionDecision("d1", accepte: false, motif: "b"))
        XCTAssertTrue(DemandesEdt.intentionAnnuler("d1").hasPrefix(DemandesEdt.familleIntention))
    }

    func testLeModuleSeMontreAuPersonnelAutorise() {
        XCTAssertTrue(Capacites.espace(me: me("prof"), droits: [Droit(action: "edt.demande_faire", portee: "mes_classes")]).contient(.demandesEdt))
        XCTAssertTrue(Capacites.espace(me: me("direction"), droits: [Droit(action: "edt.demande_traiter", portee: "etablissement")]).contient(.demandesEdt))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: []).contient(.demandesEdt))
        XCTAssertFalse(Capacites.espace(me: me("parent"), droits: [Droit(action: "edt.demande_faire", portee: "etablissement")]).contient(.demandesEdt))
    }

    func testFixturesDuContratDecodeesParLeVraiClient() async throws {
        try await ContratModule.verifier("demandes_edt", cas: [
            "mes_demandes": { _ = try await $0.mesDemandesEdt() },
            "file": { _ = try await $0.fileDemandesEdt() },
            "annuler": { _ = try await $0.annulerDemandeEdt("d1") },
            "echange": { _ = try await $0.repondreEchangeEdt("d2", accepte: true) },
            "decision": { _ = try await $0.deciderDemandeEdt("d1", accepte: true) },
        ])
    }
}
