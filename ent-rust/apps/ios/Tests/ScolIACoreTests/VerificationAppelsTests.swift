import XCTest
@testable import ScolIACore

/// Appels du jour, côté vie scolaire (socle 12, mobile), miroir de `VerificationAppelsTest.kt`.
final class VerificationAppelsTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func me(_ role: String) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: nil, passkeyCount: 1, portee: "complete")
    }

    let reponse = """
    {"jour":"2027-03-10","heure_locale":"09:40:00","delai_minutes":10,
     "seances_sans_appel":[
      {"creneau_id":"c1","classe":"2nde A","matiere":"Maths","prof_user_id":"p1","heure_debut":"08:00:00","heure_fin":"09:00:00","etat":"non_fait","minutes_depuis_debut":100,"nb_relances":0},
      {"creneau_id":"c2","classe":"1re B","matiere":"Histoire","prof_user_id":"p2","heure_debut":"09:00:00","heure_fin":"10:00:00","etat":"non_clos","minutes_depuis_debut":40,"nb_relances":2}],
     "incoherences":[{"eleve_id":"e1","nom":"Martin","prenom":"Luc","jour":"2027-03-10","kind":"absent_puis_present","detail":"Absent à 8 h, présent à 9 h"}]}
    """

    func testModulePourLaVieScolaireAvecLeDroit() {
        let droit = [Droit(action: "appel.verifier", portee: "etablissement")]
        XCTAssertTrue(Capacites.espace(me: me("prof"), droits: droit).contient(.verificationAppels))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: []).contient(.verificationAppels))
        XCTAssertFalse(Capacites.espace(me: me("parent"), droits: droit).contient(.verificationAppels))
        XCTAssertFalse(Capacites.espace(me: me("eleve"), droits: droit).contient(.verificationAppels))
    }

    func testLectureEtLibelles() async throws {
        let s = FauxServeur(["GET /vs/verification-appels": (200, reponse)])
        let v = try await client(s).verificationAppelsJour()
        let l = VerificationAppels.ordonner(v.seancesSansAppel)
        XCTAssertEqual(l.map(\.creneauId), ["c1", "c2"])
        XCTAssertEqual(VerificationAppels.titre(l[0]), "2nde A · Maths")
        XCTAssertEqual(VerificationAppels.detail(l[0]), "8 h 00 à 9 h 00 · Appel non fait · depuis 100 min")
        XCTAssertEqual(VerificationAppels.detail(l[1]), "9 h 00 à 10 h 00 · Appel commencé, pas clos · depuis 40 min · relancé 2 fois")
        XCTAssertEqual(VerificationAppels.libelleIncoherence(v.incoherences[0].kind), "Absent puis présent")
        XCTAssertEqual(VerificationAppels.nomEleve(v.incoherences[0]), "Luc Martin")
        XCTAssertEqual(VerificationAppels.resume(v), "2 séance(s) sans appel complet, 1 incohérence(s).")
        XCTAssertEqual(VerificationAppels.resume(VerificationAppelsJour(jour: "j", heureLocale: "h", delaiMinutes: 10)), "Tous les appels sont faits et cohérents.")
    }

    func testRelance() async throws {
        let s = FauxServeur(["POST /vs/appels/relancer": (201, #"{"id":"r1","creneau_id":"c1","jour":"2027-03-10","destinataire_user_id":"p1"}"#)])
        let r = try await client(s).relancerAppel("c1", jour: "2027-03-10", cle: "k1")
        XCTAssertEqual(r.id, "r1")
        let corps = String(data: s.recues[0].corps ?? Data(), encoding: .utf8) ?? ""
        XCTAssertTrue(corps.contains("\"creneau_id\":\"c1\""))
        XCTAssertEqual(VerificationAppels.intentionRelance("c1", "2027-03-10"), "vs-relance:c1:2027-03-10")
    }

    func testRefusDuServeurRemonte() async {
        let s = FauxServeur(["GET /vs/verification-appels": (403, "interdit")])
        do { _ = try await client(s).verificationAppelsJour(); XCTFail("un refus doit remonter") } catch { XCTAssertTrue(true) }
    }
}
