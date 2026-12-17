import XCTest
@testable import ScolIACore

/// Mes absences (absences du personnel, socle 15, A12) : miroir de `AbsencesPersonnelTest.kt`.
final class AbsencesPersonnelTests: XCTestCase {
    func me(_ role: String) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: nil, passkeyCount: 1, portee: "complete")
    }

    let natures = [
        NatureAbsence(code: "maladie", libelle: "Maladie", famille: "sante", texteLibrePermis: false),
        NatureAbsence(code: "formation", libelle: "Formation", famille: "service", texteLibrePermis: true),
    ]

    func absence(_ etat: String = "declaree", debut: String = "2026-12-06T23:00:00Z", fin: String = "2026-12-07T23:00:00Z") -> AbsencePersonnel {
        AbsencePersonnel(id: "a1", agentId: "g1", etat: etat, debut: debut, fin: fin)
    }

    func testModulePourToutLePersonnelEtPourLuiSeul() {
        let prof = Capacites.espace(me: me("prof"), droits: [Droit(action: "absences.lire", portee: "mes_classes")])
        XCTAssertTrue(prof.contient(.mesAbsences))
        XCTAssertEqual(prof.modules.last, .profil)
        XCTAssertTrue(Capacites.espace(me: me("secretaire"), droits: []).contient(.mesAbsences))
        XCTAssertFalse(Capacites.espace(me: me("parent"), droits: []).contient(.mesAbsences))
        XCTAssertFalse(Capacites.espace(me: me("eleve"), droits: []).contient(.mesAbsences))
        let enrol = Me(userId: "u", email: "x", etablissementId: "e", role: "prof", eleveId: nil, passkeyCount: 1, portee: "enrolement")
        XCTAssertFalse(Capacites.espace(me: enrol, droits: []).contient(.mesAbsences))
    }

    func testLectureDesJoursEtDesHeuresSaisis() {
        XCTAssertEqual(AbsencesPersonnel.jourDepuisSaisie("05/12/2026"), "2026-12-05")
        XCTAssertEqual(AbsencesPersonnel.jourDepuisSaisie(" 5/12/2026 "), "2026-12-05")
        XCTAssertNil(AbsencesPersonnel.jourDepuisSaisie("31/02/2026"), "jour inexistant")
        XCTAssertNil(AbsencesPersonnel.jourDepuisSaisie("5/12/26"), "année sur quatre chiffres")
        XCTAssertNil(AbsencesPersonnel.jourDepuisSaisie("2026-12-05"))
        XCTAssertNil(AbsencesPersonnel.jourDepuisSaisie("a/b/cdef"))
        XCTAssertEqual(AbsencesPersonnel.heureDepuisSaisie("8:30"), "08:30:00")
        XCTAssertEqual(AbsencesPersonnel.heureDepuisSaisie("08h30"), "08:30:00")
        XCTAssertNil(AbsencesPersonnel.heureDepuisSaisie("25:00"))
        XCTAssertNil(AbsencesPersonnel.heureDepuisSaisie("8"))
    }

    func testMemesRefusQueLeServeurAvantLEnvoi() {
        func e(_ s: AbsencesPersonnel.Saisie) -> String? { AbsencesPersonnel.erreur(s, natures: natures) }
        XCTAssertNil(e(.init(debut: "05/12/2026", fin: "05/12/2026")))
        XCTAssertTrue(e(.init(debut: "", fin: "05/12/2026"))!.contains("Premier jour"))
        XCTAssertTrue(e(.init(debut: "05/12/2026", fin: "x"))!.contains("Dernier jour"))
        XCTAssertTrue(e(.init(debut: "06/12/2026", fin: "05/12/2026"))!.contains("précéder"))
        XCTAssertTrue(e(.init(debut: "05/12/2026", fin: "05/12/2026", heureDebut: "08:00"))!.contains("deux heures"))
        XCTAssertTrue(e(.init(debut: "05/12/2026", fin: "05/12/2026", heureDebut: "12:00", heureFin: "08:00"))!.contains("suivre"))
        XCTAssertNil(e(.init(debut: "05/12/2026", fin: "06/12/2026", heureDebut: "12:00", heureFin: "08:00")), "jours différents : l'ordre des heures est libre")
        XCTAssertNotNil(e(.init(debut: "05/12/2026", fin: "05/12/2026", natureCode: "maladie", texteLibre: "grippe")))
        XCTAssertNotNil(e(.init(debut: "05/12/2026", fin: "05/12/2026", texteLibre: "stage")), "sans nature : refusé")
        XCTAssertNil(e(.init(debut: "05/12/2026", fin: "05/12/2026", natureCode: "formation", texteLibre: String(repeating: "🎓", count: 200))))
        XCTAssertNotNil(e(.init(debut: "05/12/2026", fin: "05/12/2026", natureCode: "formation", texteLibre: String(repeating: "🎓", count: 201))))
    }

    func testCorpsEnvoyeSeulementCeQueLAgentADit() throws {
        let c = AbsencesPersonnel.corps(.init(debut: "5/12/2026", fin: "07/12/2026", natureCode: "formation", texteLibre: " stage\tCPE ", finProvisoire: true))
        XCTAssertEqual(c, DeclarerAbsenceBody(natureCode: "formation", debut: "2026-12-05", fin: "2026-12-07", texteLibre: "stage CPE", finProvisoire: true))
        let o = try JSONSerialization.jsonObject(with: ApiClient.encodeur.encode(c)) as? [String: Any]
        XCTAssertEqual(Set(o?.keys.map { $0 } ?? []), ["nature_code", "debut", "fin", "texte_libre", "fin_provisoire"], "pas d'heures ni d'agent : journée entière, soi-même")
        let sans = AbsencesPersonnel.corps(.init(debut: "05/12/2026", fin: "05/12/2026", heureDebut: "08:30", heureFin: "12:00"))
        XCTAssertNil(sans.natureCode)
        XCTAssertEqual(sans.heureDebut, "08:30:00")
        XCTAssertEqual(sans.heureFin, "12:00:00")
        XCTAssertEqual(AbsencesPersonnel.intention(sans), AbsencesPersonnel.intention(AbsencesPersonnel.corps(.init(debut: "5/12/2026", fin: "5/12/2026", heureDebut: "8:30", heureFin: "12:00"))))
        XCTAssertNotEqual(AbsencesPersonnel.intention(sans), AbsencesPersonnel.intention(c))
    }

    func testPeriodeEnJourDeLEtablissementFinExclusive() {
        XCTAssertEqual(AbsencesPersonnel.periode(absence()), "Le 07/12/2026")
        XCTAssertEqual(AbsencesPersonnel.periode(absence(debut: "2026-12-04T23:00:00Z")), "Du 05/12/2026 au 07/12/2026")
        XCTAssertEqual(AbsencesPersonnel.periode(absence(debut: "2026-12-07T07:30:00Z", fin: "2026-12-07T11:00:00Z")), "Le 07/12/2026, de 08:30 à 12:00")
        XCTAssertEqual(AbsencesPersonnel.periode(AbsencePersonnel(id: "a", etat: "declaree", debut: "2026-12-06T23:00:00Z", fin: "2026-12-07T23:00:00Z", finProvisoire: true)), "Le 07/12/2026 (fin provisoire)")
        XCTAssertEqual(AbsencesPersonnel.dernierJourSaisie(absence()), "07/12/2026")
        // Heure d'été : minuit de Paris = 22:00 UTC la veille.
        XCTAssertEqual(AbsencesPersonnel.periode(absence(debut: "2027-07-14T22:00:00Z", fin: "2027-07-15T22:00:00Z")), "Le 15/07/2027")
        // Fraction de seconde acceptée.
        XCTAssertEqual(AbsencesPersonnel.periode(absence(debut: "2026-12-06T23:00:00.000000Z", fin: "2026-12-07T23:00:00.000000Z")), "Le 07/12/2026")
        XCTAssertEqual(AbsencesPersonnel.periode(absence(debut: "n'importe quoi")), "Dates inconnues")
    }

    func testGestesProposesSelonLEtatEtLHeure() {
        let iso = ISO8601DateFormatter()
        let avant = iso.date(from: "2026-12-01T10:00:00Z")!
        let pendant = iso.date(from: "2026-12-07T10:00:00Z")!
        let apres = iso.date(from: "2026-12-20T10:00:00Z")!
        XCTAssertTrue(AbsencesPersonnel.peutAnnuler(absence(), maintenant: avant))
        XCTAssertFalse(AbsencesPersonnel.peutAnnuler(absence(), maintenant: pendant))
        XCTAssertFalse(AbsencesPersonnel.peutAnnuler(absence("annulee"), maintenant: avant))
        XCTAssertTrue(AbsencesPersonnel.peutChangerFin(absence("validee"), maintenant: pendant))
        XCTAssertFalse(AbsencesPersonnel.peutChangerFin(absence("validee"), maintenant: apres))
        XCTAssertFalse(AbsencesPersonnel.peutChangerFin(absence("refusee"), maintenant: pendant))
        XCTAssertTrue(AbsencesPersonnel.peutConfirmer(absence("signalee")))
        XCTAssertFalse(AbsencesPersonnel.peutConfirmer(absence("declaree")))
        XCTAssertTrue(AbsencesPersonnel.estAVenir(absence(), maintenant: pendant))
        XCTAssertFalse(AbsencesPersonnel.estAVenir(absence(), maintenant: apres))
        XCTAssertFalse(AbsencesPersonnel.estAVenir(absence("annulee"), maintenant: avant))
        XCTAssertEqual(AbsencesPersonnel.libelleEtat("validee"), "Validée")
        XCTAssertEqual(AbsencesPersonnel.libelleEtat("zzz"), "État inconnu")
    }

    static let absenceJson = #"{"id":"a1","agent_id":"g1","etat":"declaree","debut":"2026-12-06T23:00:00Z","fin":"2026-12-07T23:00:00Z","fin_provisoire":false,"nature_code":"maladie","nature_libelle":"Maladie","decision":"interne","confirmee_par":"agent","circuit":[],"cle_inconnue":1}"#

    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, appli: "ios/1.0.0 (build 1)", nouvelleCle: { "cle-1" })
    }

    func testDeclarerPorteUneCleEtLitLesChevauchements() async throws {
        let s = FauxServeur(["POST /personnels/absences": (201, #"{"absences":[\#(Self.absenceJson)],"chevauchements":["b2"]}"#)])
        let d = try await client(s).declarerAbsence(AbsencesPersonnel.corps(.init(debut: "07/12/2026", fin: "07/12/2026", natureCode: "maladie")))
        XCTAssertEqual(d.absences.first?.natureLibelle, "Maladie")
        XCTAssertEqual(d.chevauchements, ["b2"])
        XCTAssertEqual(s.recues.first?.entetes["Idempotency-Key"], "cle-1")
    }

    func testLecturesEtGestesAppellentLesBonnesRoutes() async throws {
        let s = FauxServeur([
            "GET /personnels/absences/natures": (200, #"[{"code":"maladie","libelle":"Maladie","famille":"sante","texte_libre_permis":false,"piece_attendue":"arret"}]"#),
            "GET /personnels/absences/moi": (200, "[\(Self.absenceJson)]"),
            "POST /personnels/absences/a1/annuler": (200, Self.absenceJson),
            "POST /personnels/absences/a1/prolonger": (200, Self.absenceJson),
            "POST /personnels/absences/a1/ecourter": (200, Self.absenceJson),
            "POST /personnels/absences/a1/confirmer": (200, Self.absenceJson),
        ])
        let c = client(s)
        let n = try await c.naturesAbsence()
        XCTAssertEqual(n.first?.code, "maladie")
        let m = try await c.mesAbsencesPersonnel()
        XCTAssertEqual(m.first?.id, "a1")
        _ = try await c.annulerAbsence("a1")
        _ = try await c.prolongerAbsence("a1", AbsencesPersonnel.corpsFin("09/12/2026")!)
        _ = try await c.ecourterAbsence("a1", ChangerFinAbsenceBody(fin: "2026-12-06"))
        _ = try await c.confirmerAbsence("a1", ConfirmerAbsenceBody(natureCode: "maladie"))
        let envoyees = s.recues.map { "\($0.methode) \(String($0.url.absoluteString.dropFirst(FauxServeur.base.absoluteString.count)))" }
        XCTAssertEqual(envoyees, [
            "GET /personnels/absences/natures", "GET /personnels/absences/moi", "POST /personnels/absences/a1/annuler",
            "POST /personnels/absences/a1/prolonger", "POST /personnels/absences/a1/ecourter", "POST /personnels/absences/a1/confirmer",
        ])
        XCTAssertEqual(String(data: s.recues[2].corps ?? Data(), encoding: .utf8), "{}", "annuler : corps vide mais JSON")
        XCTAssertTrue(String(data: s.recues[3].corps ?? Data(), encoding: .utf8)!.contains("\"fin\":\"2026-12-09\""))
        XCTAssertNil(AbsencesPersonnel.corpsFin("n'importe quoi"))
    }

    func testMessageDeCoupurePrudent() {
        XCTAssertFalse(AbsencesPersonnel.messageCoupure.contains("rien n'est parti"))
        XCTAssertTrue(AbsencesPersonnel.messageCoupure.contains("peut-être"))
    }

    // MARK: Absences de l'équipe

    func testModuleEquipePourLesValideursEtLOrganisationSeulement() {
        func e(_ d: String...) -> Espace { Capacites.espace(me: me("direction"), droits: d.map { Droit(action: $0, portee: "etablissement") }) }
        XCTAssertFalse(e().contient(.absencesEquipe))
        XCTAssertTrue(e("personnels.absences.valider").contient(.absencesEquipe))
        XCTAssertTrue(e("personnels.absences.lire_organisation").contient(.absencesEquipe))
        XCTAssertFalse(e("absences.lire").contient(.absencesEquipe))
        XCTAssertFalse(Capacites.espace(me: me("parent"), droits: [Droit(action: "personnels.absences.valider", portee: "etablissement")]).contient(.absencesEquipe))
        XCTAssertTrue(e("personnels.absences.valider").contient(.mesAbsences), "le valideur déclare aussi la sienne")
    }

    func testJoursDeLEquipeEnHeureDeParis() {
        let iso = ISO8601DateFormatter()
        // 23:30 UTC le 6 décembre = 00:30 à Paris le 7.
        XCTAssertEqual(AbsencesPersonnel.aujourdhui(maintenant: iso.date(from: "2026-12-06T23:30:00Z")!), "2026-12-07")
        XCTAssertEqual(AbsencesPersonnel.jourDecale("2026-12-07", 1), "2026-12-08")
        XCTAssertEqual(AbsencesPersonnel.jourDecale("2026-12-01", -1), "2026-11-30")
        XCTAssertNil(AbsencesPersonnel.jourDecale("zzz", 1))
        XCTAssertEqual(AbsencesPersonnel.jourLisible("2026-12-07"), "lundi 07/12/2026")
        let a = AbsenceOrganisation(id: "a1", agentId: "g1", agentLabel: "Severus Rogue", debut: "2026-12-06T23:00:00Z", fin: "2026-12-07T23:00:00Z", confirmee: true)
        XCTAssertEqual(AbsencesPersonnel.ligneEquipe(a), "Severus Rogue · Le 07/12/2026")
        let b = AbsenceOrganisation(id: "a1", agentLabel: "Severus Rogue", debut: a.debut, fin: a.fin, confirmee: false)
        XCTAssertEqual(AbsencesPersonnel.ligneEquipe(b), "Severus Rogue · Le 07/12/2026 · à confirmer")
        XCTAssertEqual(AbsencesPersonnel.ligneEquipe(AbsenceOrganisation(id: "a1", debut: a.debut, fin: a.fin)), "Un agent · Le 07/12/2026")
    }

    func testDecisionDuValideurSeulementSurUneAbsenceEnAttente() {
        XCTAssertTrue(AbsencesPersonnel.peutDecider(absence("declaree")))
        XCTAssertTrue(AbsencesPersonnel.peutDecider(absence("en_instruction")))
        XCTAssertFalse(AbsencesPersonnel.peutDecider(absence("validee")))
        XCTAssertFalse(AbsencesPersonnel.peutDecider(absence("signalee")), "non confirmée : rien à décider")
        XCTAssertNil(AbsencesPersonnel.erreurNote(String(repeating: "x", count: 1000)))
        XCTAssertNotNil(AbsencesPersonnel.erreurNote(String(repeating: "x", count: 1001)))
        XCTAssertNil(AbsencesPersonnel.noteOuNil("  \t "))
        XCTAssertEqual(AbsencesPersonnel.noteOuNil(" pas\tconforme "), "pas conforme")
        XCTAssertNotEqual(AbsencesPersonnel.intentionDecision("valider", "a1"), AbsencesPersonnel.intentionDecision("refuser", "a1"))
        XCTAssertNotEqual(AbsencesPersonnel.intentionDecision("refuser", "a1", "x"), AbsencesPersonnel.intentionDecision("refuser", "a1", "y"))
    }

    func testEquipeAppelleLesBonnesRoutes() async throws {
        let s = FauxServeur([
            "GET /personnels/absences/organisation?du=2026-12-07&au=2026-12-07": (200, #"[{"id":"a1","agent_id":"g1","agent_label":"Severus Rogue","debut":"2026-12-06T23:00:00Z","fin":"2026-12-07T23:00:00Z","confirmee":false}]"#),
            "GET /personnels/absences/a-valider": (200, "[\(Self.absenceJson)]"),
            "POST /personnels/absences/a1/valider": (200, Self.absenceJson),
            "POST /personnels/absences/a1/refuser": (200, Self.absenceJson),
        ])
        let c = client(s)
        let equipe = try await c.absencesEquipe(du: "2026-12-07", au: "2026-12-07")
        XCTAssertFalse(equipe[0].confirmee)
        let file = try await c.absencesAValider()
        XCTAssertEqual(file.first?.id, "a1")
        _ = try await c.validerAbsence("a1")
        _ = try await c.refuserAbsence("a1", note: "dossier incomplet")
        XCTAssertEqual(String(data: s.recues[2].corps ?? Data(), encoding: .utf8), "{}", "valider : corps vide mais JSON")
        XCTAssertTrue(String(data: s.recues[3].corps ?? Data(), encoding: .utf8)!.contains("\"note\":\"dossier incomplet\""))
        XCTAssertEqual(s.recues[2].entetes["Idempotency-Key"], "cle-1")
    }

    func testFixturesDuContratDecodeesParLeVraiClient() async throws {
        try await ContratModule.verifier("absences_personnel", cas: [
            "natures": { _ = try await $0.naturesAbsence() },
            "declarer": { _ = try await $0.declarerAbsence(AbsencesPersonnel.corps(.init(debut: "20/09/2027", fin: "21/09/2027"))) },
            "moi": { _ = try await $0.mesAbsencesPersonnel() },
            "prolonger": { _ = try await $0.prolongerAbsence("a1", ChangerFinAbsenceBody(fin: "2027-09-23")) },
            "ecourter": { _ = try await $0.ecourterAbsence("a1", ChangerFinAbsenceBody(fin: "2027-09-22")) },
            "confirmer": { _ = try await $0.confirmerAbsence("a1") },
            "annuler": { _ = try await $0.annulerAbsence("a1") },
            "organisation": { _ = try await $0.absencesEquipe(du: "2027-09-20", au: "2027-09-22") },
            "a_valider": { _ = try await $0.absencesAValider() },
            "valider": { _ = try await $0.validerAbsence("a1") },
            "refuser": { _ = try await $0.refuserAbsence("a1", note: "Dossier incomplet") },
        ])
    }
}
