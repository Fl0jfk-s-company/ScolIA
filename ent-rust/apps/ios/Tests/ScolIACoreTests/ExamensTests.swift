import XCTest
@testable import ScolIACore

/// Examens, côté famille (socle 38, lecture seule), miroir de `ExamensTest.kt`.
final class ExamensTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func me(_ role: String, eleve: String? = nil) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: eleve, passkeyCount: 1, portee: "complete")
    }

    let convocations = """
    [{"candidat_id":"k2","eleve_id":"e1","epreuve_id":"p2","libelle":"Mathématiques","debut":"2026-06-19T07:30:00Z","duree_minutes":90,"salle":"B12","numero_table":4,"materiel":"Calculatrice","modifiee":true,"mesures":["Tiers-temps"]},
     {"candidat_id":"k1","eleve_id":"e1","epreuve_id":"p1","libelle":"Français","debut":"2026-06-18T07:30:00.123456Z","duree_minutes":180,"salle":"","numero_table":0,"materiel":null,"modifiee":false,"mesures":[]},
     {"candidat_id":"k3","eleve_id":"e2","epreuve_id":"p3","libelle":"Histoire","debut":"2026-06-18T12:00:00Z","duree_minutes":45,"salle":"A1","numero_table":1,"modifiee":false,"mesures":[]}]
    """

    func testModulePourLaFamilleSeulement() {
        XCTAssertTrue(Capacites.espace(me: me("parent"), droits: []).contient(.examens))
        XCTAssertFalse(Capacites.espace(me: me("eleve", eleve: "el1"), droits: []).contient(.examens))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: [Droit(action: "cahier.ecrire", portee: "mes_classes")]).contient(.examens))
        XCTAssertEqual(Capacites.espace(me: me("parent"), droits: []).modules.last, .profil)
    }

    func testConvocationsFiltreesParEnfantEtTriees() async throws {
        let s = FauxServeur(["GET /examens/mes-convocations": (200, convocations)])
        let l = try await client(s).mesConvocationsExamens()
        XCTAssertEqual(l.count, 3)
        XCTAssertEqual(Examens.convocationsDe("e1", l).map(\.libelle), ["Français", "Mathématiques"])
        XCTAssertEqual(Examens.convocationsDe("e2", l).map(\.libelle), ["Histoire"])
        XCTAssertTrue(Examens.convocationsDe("inconnu", l).isEmpty)
    }

    func testHeuresDeParisEtDurees() {
        // Juin : Paris est en UTC+2 ; décembre : UTC+1.
        XCTAssertEqual(Examens.dateHeure("2026-06-19T07:30:00Z"), "19/06/2026 à 09:30")
        XCTAssertEqual(Examens.dateHeure("2026-06-18T07:30:00.123456Z"), "18/06/2026 à 09:30")
        XCTAssertEqual(Examens.dateHeure("2026-12-15T09:00:00Z"), "15/12/2026 à 10:00")
        XCTAssertEqual(Examens.dateHeure("illisible"), "illisible")
        XCTAssertEqual(Examens.duree(45), "45 min")
        XCTAssertEqual(Examens.duree(120), "2 h")
        XCTAssertEqual(Examens.duree(90), "1 h 30")
    }

    func testDetailsDeConvocation() async throws {
        let s = FauxServeur(["GET /examens/mes-convocations": (200, convocations)])
        let e1 = Examens.convocationsDe("e1", try await client(s).mesConvocationsExamens())
        XCTAssertEqual(Examens.detailConvocation(e1[0]), "18/06/2026 à 09:30 · 3 h · Salle à venir")
        XCTAssertEqual(Examens.detailConvocation(e1[1]), "19/06/2026 à 09:30 · 1 h 30 · Salle B12, table 4")
        XCTAssertEqual(Examens.complementsConvocation(e1[0]), [])
        XCTAssertEqual(Examens.complementsConvocation(e1[1]), ["Modifiée depuis la première publication", "Matériel : Calculatrice", "Aménagements prévus : Tiers-temps"])
    }

    func testCertificationsEtInvitations() async throws {
        let s = FauxServeur([
            "GET /examens/eleves/e1/certifications": (200, """
            [{"passage_id":"a","eleve_id":"e1","certification":"Pix","passe_le":"2026-05-02","resultat":"echoue","niveau":null,"attestation_id":null,"attestation_le":null},
             {"passage_id":"b","eleve_id":"e1","certification":"PSC1","passe_le":"2026-05-20","resultat":"reussi","niveau":"Complet","attestation_id":"x","attestation_le":"2026-05-21T08:00:00Z"}]
            """),
            "GET /examens/eleves/e1/invitations": (200, """
            [{"ceremonie_id":"c1","titre":"Remise 2025","lieu":null,"a_lieu_le":"2025-07-03T16:30:00Z","etat":"tenue","presence":"confirmee","accord_responsable":true,"opposition":false,"majeur":false},
             {"ceremonie_id":"c2","titre":"Remise des diplômes","lieu":"Gymnase","a_lieu_le":"2026-07-03T16:30:00Z","etat":"convoquee","presence":"attendue","accord_responsable":false,"opposition":true,"majeur":false}]
            """),
        ])
        let p = Examens.ordonnerPassages(try await client(s).certificationsEleve("e1"))
        XCTAssertEqual(p.map(\.certification), ["PSC1", "Pix"])
        XCTAssertEqual(Examens.detailPassage(p[0]), "Passé le 20/05/2026 · niveau Complet · attestation disponible")
        XCTAssertEqual(Examens.detailPassage(p[1]), "Passé le 02/05/2026")
        XCTAssertEqual(Examens.libelleResultat("reussi"), "Réussi")
        XCTAssertEqual(Examens.libelleResultat("echoue"), "Non réussi")

        let i = Examens.ordonnerInvitations(try await client(s).invitationsEleve("e1"))
        XCTAssertEqual(i.map(\.ceremonieId), ["c2", "c1"])
        XCTAssertEqual(Examens.detailInvitation(i[0]), "03/07/2026 à 18:30 · Gymnase · Convocations envoyées")
        XCTAssertEqual(Examens.decisionsInvitation(i[0]), ["Réponse attendue", "Accord de publication non donné", "Opposition au droit à l'image déposée"])
        XCTAssertEqual(Examens.decisionsInvitation(i[1]), ["Présence confirmée", "Accord de publication donné", "Aucune opposition déposée"])
    }

    func testPassagesOrauxTriesEtLibelles() async throws {
        let s = FauxServeur(["GET /examens/oral/mes-passages": (200, """
        [{"epreuve_id":"p1","candidat_id":"k1","jury":"Jury 2","debut":"2026-06-22T08:30:00Z","fin":"2026-06-22T08:50:00Z","salle_epreuve_id":null,"etat":"planifie"},
         {"epreuve_id":"p1","candidat_id":"k1","jury":"Jury 1","debut":"2026-06-21T08:00:00Z","fin":"2026-06-21T08:20:00Z","salle_epreuve_id":"s1","etat":"passe"}]
        """)])
        let l = Examens.ordonnerPassagesOraux(try await client(s).mesPassagesOraux())
        XCTAssertEqual(l.map(\.jury), ["Jury 1", "Jury 2"])
        XCTAssertEqual(Examens.detailPassageOral(l[0]), "21/06/2026 à 10:00 – 10:20 · Jury 1")
        XCTAssertEqual(Examens.libelleEtatPassageOral("passe"), "Passé")
        XCTAssertEqual(Examens.libelleEtatPassageOral("planifie"), "Planifié")
        XCTAssertEqual(Examens.libelleEtatPassageOral("absent"), "Absent")
    }

    func testRefusDuServeurRemonte() async {
        let s = FauxServeur(["GET /examens/eleves/e1/certifications": (403, "interdit")])
        do {
            _ = try await client(s).certificationsEleve("e1")
            XCTFail("un refus doit remonter")
        } catch {
            XCTAssertTrue(true)
        }
    }
}
