import XCTest
@testable import ScolIACore

/// Formulaires à remplir (socle 18), miroir de `FormulairesTest.kt`.
final class FormulairesTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    let structureJson = """
    {"formulaire_id":"f1","version_id":"v1","numero":2,"publiee":true,"champ_futur":1,"sections":[
      {"id":"s1","ordre":1,"titre":"Sortie","aide":null,"questions":[
        {"id":"q1","section_id":"s1","ordre":1,"type":"oui_non","libelle":"Allergie ?","aide":null,"obligatoire":true,"sensibilite":"C2",
         "options":[{"id":"o-oui","ordre":1,"libelle":"Oui"},{"id":"o-non","ordre":2,"libelle":"Non"}],"lignes":[],"conditions":[]},
        {"id":"q2","section_id":"s1","ordre":2,"type":"texte_court","libelle":"Laquelle ?","obligatoire":true,"longueur_max":10,
         "options":[],"lignes":[],"conditions":[{"id":"c1","depend_de_question_id":"q1","option_id":"o-oui","operateur":"egal"}]},
        {"id":"q3","section_id":"s1","ordre":3,"type":"accord","libelle":"Droit à l'image","obligatoire":true,"objet_accord_code":"image",
         "options":[],"lignes":[],"conditions":[]},
        {"id":"q4","section_id":"s1","ordre":4,"type":"nombre","libelle":"Pointure","obligatoire":false,"min_nombre":20.0,"max_nombre":50.0,
         "options":[],"lignes":[],"conditions":[]}]}]}
    """

    func structure() throws -> FrmStructure {
        try ApiClient.decodeur.decode(FrmStructure.self, from: Data(structureJson.utf8))
    }

    func question(_ id: String) throws -> FrmQuestion { try XCTUnwrap(structure().sections[0].questions.first { $0.id == id }) }

    func testDecodeLaListeEtLaStructure() async throws {
        let s = FauxServeur([
            "GET /frm/a-repondre": (200, #"[{"formulaire_id":"f1","titre":"Sortie","eleve_id":"e1","echeance":"2026-12-20T00:00:00Z","deja_repondu":true}]"#),
            "GET /frm/f1/eleves/e1": (200, structureJson),
        ])
        let l = try await client(s).formulairesARepondre()
        XCTAssertEqual(l[0].titre, "Sortie")
        XCTAssertEqual(Formulaires.libelleEcheance(l[0].echeance), "À rendre avant le 20/12/2026")
        XCTAssertEqual(Formulaires.libelleEtat(l[0]), "Déjà répondu : vous pouvez corriger")
        let st = try await client(s).formulairePourRepondre("f1", eleveId: "e1")
        XCTAssertEqual(st.sections[0].questions.count, 4)
    }

    func testVisibiliteCommeLeServeur() throws {
        let st = try structure()
        XCTAssertFalse(Formulaires.visibles(st, [:]).contains("q2"))
        XCTAssertTrue(Formulaires.visibles(st, ["q1": FrmSaisie(options: ["o-oui"])]).contains("q2"))
        XCTAssertFalse(Formulaires.visibles(st, ["q1": FrmSaisie(options: ["o-non"])]).contains("q2"))
    }

    func testObligatoireLimitesEtFormats() throws {
        XCTAssertEqual(Formulaires.erreur(try question("q1"), nil), "Réponse obligatoire.")
        XCTAssertNil(Formulaires.erreur(try question("q4"), nil))
        XCTAssertEqual(Formulaires.erreur(try question("q4"), FrmSaisie(texte: "19")), "Au moins 20.")
        XCTAssertEqual(Formulaires.erreur(try question("q4"), FrmSaisie(texte: "51,5")), "Au plus 50.")
        XCTAssertNil(Formulaires.erreur(try question("q4"), FrmSaisie(texte: "38,5")))
        XCTAssertEqual(Formulaires.erreur(try question("q2"), FrmSaisie(texte: "01234567890")), "Réponse de 10 caractères au plus.")
        XCTAssertEqual(Formulaires.erreur(try question("q1"), FrmSaisie(options: ["inconnu"])), "Choisissez une seule réponse.")
    }

    func testDatesEtHeures() {
        XCTAssertEqual(Formulaires.dateIso("25/12/2026"), "2026-12-25")
        XCTAssertEqual(Formulaires.dateIso("2026-12-5"), "2026-12-05")
        XCTAssertNil(Formulaires.dateIso("31/02/2026"))
        XCTAssertNil(Formulaires.dateIso("demain"))
        XCTAssertEqual(Formulaires.heureIso("8h30"), "08:30:00")
        XCTAssertEqual(Formulaires.heureIso("8h"), "08:00:00")
        XCTAssertEqual(Formulaires.heureIso("14:05"), "14:05:00")
        XCTAssertNil(Formulaires.heureIso("25:00"))
        XCTAssertNil(Formulaires.heureIso("midi"))
    }

    func testAccordObligatoireRenvoieVersLeWebEtNEstPasEnvoye() throws {
        let st = try structure()
        let saisies = ["q1": FrmSaisie(options: ["o-non"])]
        XCTAssertEqual(Formulaires.aTerminerSurLeWeb(st, saisies).map(\.id), ["q3"])
        XCTAssertTrue(Formulaires.erreurs(st, saisies).isEmpty)
        XCTAssertEqual(Formulaires.corps(eleveId: "e1", st, saisies).valeurs.map(\.questionId), ["q1"])
    }

    func testCorrigerUneReponseDejaDonneeRenvoieVersLeWeb() throws {
        let st = try structure()
        let saisies = ["q1": FrmSaisie(options: ["o-non"])]
        XCTAssertEqual(Formulaires.aTerminerSurLeWeb(st, saisies, dejaRepondu: true).map(\.id), ["q3"])
        let info = FrmQuestion(id: "qi", type: "information", libelle: "Info")
        XCTAssertTrue(Formulaires.informationSeule(info))
        XCTAssertNil(Formulaires.erreur(info, nil))
    }

    func testUneQuestionMasqueeNePartPas() throws {
        let saisies = ["q1": FrmSaisie(options: ["o-non"]), "q2": FrmSaisie(texte: "arachide")]
        XCTAssertEqual(Formulaires.corps(eleveId: "e1", try structure(), saisies).valeurs.map(\.questionId), ["q1"])
    }

    func testRepondreEnvoieLeCorpsAvecLaCle() async throws {
        let s = FauxServeur(["POST /frm/f1/repondre": (200, #"{"soumission_id":"s9","version_numero":2,"remplace_une_reponse":true,"decisions":[]}"#)])
        let saisies = ["q1": FrmSaisie(options: ["o-oui"]), "q2": FrmSaisie(texte: " arachide "), "q4": FrmSaisie(texte: "38,5")]
        let corps = Formulaires.corps(eleveId: "e1", try structure(), saisies)
        let r = try await client(s).repondreFormulaire("f1", corps, cle: "k1")
        XCTAssertEqual(Formulaires.libelleRecu(r), "Votre réponse a été remplacée.")
        let req = try XCTUnwrap(s.recues.first)
        XCTAssertEqual(req.entetes["Idempotency-Key"], "k1")
        let j = try XCTUnwrap(JSONSerialization.jsonObject(with: req.corps ?? Data()) as? [String: Any])
        XCTAssertEqual(j["eleve_id"] as? String, "e1")
        let v = try XCTUnwrap(j["valeurs"] as? [[String: Any]])
        XCTAssertEqual(v.map { $0["question_id"] as? String }, ["q1", "q2", "q4"])
        XCTAssertEqual(v[1]["texte"] as? String, "arachide")
        XCTAssertEqual(v[2]["nombre"] as? Double, 38.5)
        XCTAssertEqual(Formulaires.intention(formulaireId: "f1", corps), Formulaires.intention(formulaireId: "f1", Formulaires.corps(eleveId: "e1", try structure(), saisies)))
    }

    func testSondageAnonymeSansEleveNiCle() async throws {
        let s = FauxServeur([
            "GET /frm/a-repondre": (200, #"[{"formulaire_id":"f9","titre":"Climat","eleve_id":"e1","echeance":null,"deja_repondu":false,"anonyme":true}]"#),
            "POST /frm/f9/repondre-anonyme": (200, #"{"enregistre":true,"notice":"..."}"#),
        ])
        let c = client(s)
        let a = try await c.formulairesARepondre()[0]
        XCTAssertTrue(a.anonyme)
        XCTAssertEqual(Formulaires.libelleEtat(a), "Sondage anonyme : à remplir")
        let corps = Formulaires.corpsAnonyme(FrmReponseBody(eleveId: "e1", valeurs: [FrmValeurBody(questionId: "q1", optionIds: ["o-oui"])]))
        let recu = try await c.repondreFormulaireAnonyme("f9", corps)
        XCTAssertTrue(recu.anonyme)
        XCTAssertTrue(Formulaires.libelleRecu(recu).contains("n'est pas reliée à votre nom"))
    }
}
