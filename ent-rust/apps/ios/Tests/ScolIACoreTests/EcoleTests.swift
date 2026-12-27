import XCTest
@testable import ScolIACore

/// Premier degré (socle 50, E50-8), miroir de `EcoleTest.kt`.
final class EcoleTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func dateFr(_ j: String) -> String { j.split(separator: "-").reversed().joined(separator: "/") }

    let eleves = [
        EleveClasseEcole(id: "e2", nom: "Martin", prenom: "Zoé"),
        EleveClasseEcole(id: "e1", nom: "Durand", prenom: "Léo"),
        EleveClasseEcole(id: "e3", nom: "Durand", prenom: "Alice"),
    ]

    func corps(_ r: RequeteHttp) throws -> [String: Any] {
        try JSONSerialization.jsonObject(with: r.corps!) as! [String: Any]
    }

    func testLeModuleNEstProposeQuAuPersonnelQuiEnseigneOuDirige() {
        func ctx(_ p: Profil, _ droits: [Droit] = [], enseigne: Bool = false) -> ContexteModule {
            ContexteModule(profil: p, droits: droits, enseigne: enseigne, dejaVisibles: [])
        }
        XCTAssertTrue(Ecole.declaration.visiblePour(ctx(.personnel, enseigne: true)))
        XCTAssertTrue(Ecole.declaration.visiblePour(ctx(.personnel, [Droit(action: "appel.faire_tout", portee: "etablissement", cibles: [])])))
        XCTAssertTrue(Ecole.declaration.visiblePour(ctx(.personnel, [Droit(action: "cahier.viser", portee: "etablissement", cibles: [])])))
        XCTAssertFalse(Ecole.declaration.visiblePour(ctx(.personnel)))
        XCTAssertFalse(Ecole.declaration.visiblePour(ctx(.famille, enseigne: true)))
        XCTAssertFalse(Ecole.declaration.visiblePour(ctx(.eleve, enseigne: true)))
    }

    func testLesClassesDuPremierDegreSontReconnuesSinonToutesRestent() {
        XCTAssertEqual(Ecole.niveauPremierDegre("CE1"), true)
        XCTAssertEqual(Ecole.niveauPremierDegre("ce1-ce2"), true)
        XCTAssertEqual(Ecole.niveauPremierDegre("4EME"), false)
        XCTAssertNil(Ecole.niveauPremierDegre(nil))
        let ecole = ClasseEcole(id: "c1", anneeId: "a", code: "CE1-A", libelle: "CE1 A", niveau: "CE1")
        let college = ClasseEcole(id: "c2", anneeId: "a", code: "4B", libelle: "4B", niveau: "4EME")
        let inconnue = ClasseEcole(id: "c3", anneeId: "a", code: "X")
        XCTAssertEqual(Ecole.classesAffichees([ecole, college, inconnue]).map(\.id), ["c1", "c3"])
        XCTAssertEqual(Ecole.classesAffichees([college]).map(\.id), ["c2"])
        XCTAssertEqual(Ecole.titreClasse(ecole), "CE1 A")
        XCTAssertEqual(Ecole.titreClasse(inconnue), "X")
    }

    func testLesElevesSontTriesEtLimitesAuxAttendus() {
        XCTAssertEqual(Ecole.elevesTries(eleves).map(\.id), ["e3", "e1", "e2"])
        XCTAssertEqual(Ecole.elevesTries(eleves, attendus: ["e2", "e1"]).map(\.id), ["e1", "e2"])
        // Un attendu absent de la liste de la classe reste affiché.
        XCTAssertEqual(Ecole.elevesTries(eleves, attendus: ["e1", "x"]).map(\.id), ["x", "e1"])
        XCTAssertEqual(Ecole.nomEleve(eleves, "e2"), "Zoé Martin")
        XCTAssertEqual(Ecole.nomEleve(eleves, "inconnu"), "Élève")
    }

    func testLaDemiJourneeParDefautSuitLHeure() {
        XCTAssertEqual(Ecole.demiJourneeParDefaut(heure: 8), "matin")
        XCTAssertEqual(Ecole.demiJourneeParDefaut(heure: 11), "matin")
        XCTAssertEqual(Ecole.demiJourneeParDefaut(heure: 12), "apres_midi")
        XCTAssertEqual(Ecole.libelleDemiJournee("apres_midi"), "Après-midi")
    }

    func testTousPresentsNeTouchePasAuxElevesDejaPointes() {
        let avant = ["e1": SaisieAppel(statut: "absent", motif: "maladie"), "e2": SaisieAppel(statut: "retard", heure: "08:40")]
        let apres = Ecole.toutPresent(["e1", "e2", "e3"], avant)
        XCTAssertEqual(apres["e1"]?.statut, "absent")
        XCTAssertEqual(apres["e2"]?.statut, "retard")
        XCTAssertEqual(apres["e3"]?.statut, "present")
        XCTAssertTrue(Ecole.sansStatut(["e1", "e2", "e3"], apres).isEmpty)
        XCTAssertEqual(Ecole.sansStatut(["e1", "e3"], avant), ["e3"])
    }

    func testLesLignesEnvoyeesRespectentLeContratDuServeur() {
        let l = Ecole.lignesAEnvoyer([
            "e1": SaisieAppel(statut: "present", heure: "08:20", motif: "maladie"),
            "e2": SaisieAppel(statut: "absent", motif: "maladie"),
            "e3": SaisieAppel(statut: "retard", heure: "8h45", motif: "maladie"),
            "e4": SaisieAppel(statut: nil),
        ])
        XCTAssertEqual(l.count, 3)
        XCTAssertEqual(l[0], LigneAppelEcoleSaisie(eleveId: "e1", statut: "present"))
        XCTAssertEqual(l[1], LigneAppelEcoleSaisie(eleveId: "e2", statut: "absent", motif: "maladie"))
        XCTAssertEqual(l[2], LigneAppelEcoleSaisie(eleveId: "e3", statut: "retard", heureArrivee: "08:45:00"))
    }

    func testUnRetardSansHeureValideEstRefuseAvantLEnvoi() {
        XCTAssertEqual(Ecole.erreurSaisie(["e1": SaisieAppel(statut: "retard")], eleves), "Léo Durand : Heure d'arrivée au format 08:20.")
        XCTAssertNil(Ecole.erreurSaisie(["e1": SaisieAppel(statut: "retard", heure: "08:40"), "e2": SaisieAppel(statut: "absent")], eleves))
    }

    func testLeResumeCompteLesAttendusSeulement() {
        let s = ["e1": SaisieAppel(statut: "present"), "e2": SaisieAppel(statut: "absent"), "e9": SaisieAppel(statut: "present")]
        XCTAssertEqual(Ecole.resume(["e1", "e2", "e3"], s), "1 présent · 1 absent · 0 en retard · 1 à pointer")
        XCTAssertTrue(Ecole.confirmationCloture(["e1"], s, demi: "matin").hasPrefix("Clôturer l'appel du matin ?"))
    }

    func testLaReouvertureExigeUnMotifCodeConnu() {
        XCTAssertTrue(Ecole.motifReouvertureValide("erreur_saisie"))
        XCTAssertFalse(Ecole.motifReouvertureValide("maladie"))
        XCTAssertTrue(Ecole.peutRouvrirAppel(role: "direction"))
        XCTAssertFalse(Ecole.peutRouvrirAppel(role: "prof"))
        XCTAssertFalse(Ecole.motifReouvertureValide("inconnu"))
        XCTAssertFalse(Ecole.motifReouvertureValide(""))
        XCTAssertFalse(Ecole.motifReouvertureValide("n'importe quoi"))
    }

    func testLeCahierJournalValideEtTrieLesEntrees() {
        XCTAssertNil(Ecole.erreurCahier([]))
        XCTAssertEqual(Ecole.erreurCahier([EntreeEdition(contenu: "  ")]), "L'entrée 1 est vide : rédigez-la ou supprimez-la.")
        XCTAssertNotNil(Ecole.erreurCahier([EntreeEdition(contenu: String(repeating: "x", count: 2001))]))
        XCTAssertNil(Ecole.erreurCahier([EntreeEdition(contenu: String(repeating: "x", count: 2000))]))
        XCTAssertNotNil(Ecole.erreurCahier(Array(repeating: EntreeEdition(contenu: "a"), count: 41)))
        let envoi = Ecole.entreesAEnvoyer([
            EntreeEdition(demiJournee: "apres_midi", domaine: "eps", contenu: " Course longue "),
            EntreeEdition(demiJournee: "matin", domaine: "francais", contenu: "Dictée"),
            EntreeEdition(demiJournee: "matin", domaine: "mathematiques", contenu: "Calcul mental"),
        ])
        XCTAssertEqual(envoi.map(\.contenu), ["Dictée", "Calcul mental", "Course longue"])
        XCTAssertEqual(Ecole.domainesCahier.count, 13)
        XCTAssertTrue(Ecole.domainesCahier.allSatisfy { Ecole.libelleDomaine($0) != $0 })
    }

    func testLeLivretExigeTousLesDomainesEtUneAppreciationPourLeVisa() {
        let l = LivretPeriode(eleveId: "e1", anneeId: "a1", periode: "T1", domainesAttendus: ["francais", "mathematiques"])
        XCTAssertFalse(Ecole.pretAViser(l, ["francais": "atteints"], "Bien"))
        XCTAssertFalse(Ecole.pretAViser(l, ["francais": "atteints", "mathematiques": "depasses"], " "))
        XCTAssertTrue(Ecole.pretAViser(l, ["francais": "atteints", "mathematiques": "depasses"], "Bien"))
        let c1 = ["langage", "eps", "arts", "mathematiques", "explorer_le_monde"]
        let gsCp = LivretPeriode(eleveId: "e1", anneeId: "a1", periode: "T1", domainesAttendus: c1 + ["francais", "langues_vivantes", "emc", "sciences", "histoire_geographie", "numerique"])
        XCTAssertTrue(Ecole.pretAViser(gsCp, Dictionary(uniqueKeysWithValues: c1.map { ($0, "atteints") }), "Bien"))
        XCTAssertFalse(Ecole.pretAViser(gsCp, ["langage": "atteints"], "Bien"))
        let vise = LivretPeriode(eleveId: "e1", anneeId: "a1", periode: "T1", domainesAttendus: ["francais", "mathematiques"], vise: true)
        XCTAssertFalse(Ecole.pretAViser(vise, ["francais": "atteints", "mathematiques": "depasses"], "Bien"))
        XCTAssertEqual(Ecole.positionsAEnvoyer(l.domaines, ["francais": "atteints", "hors_cycle": "atteints"]), [PositionLivret(domaine: "francais", maitrise: "atteints")])
        XCTAssertEqual(Ecole.resumeLivret(l, ["francais": "atteints"]), "1 domaine sur 2 positionné.")
        XCTAssertEqual(Ecole.resumeLivret(vise, [:]), "Livret visé par la direction.")
        XCTAssertNil(Ecole.erreurAppreciation(String(repeating: "x", count: 600)))
        XCTAssertNotNil(Ecole.erreurAppreciation(String(repeating: "x", count: 601)))
        XCTAssertEqual(Set(Ecole.maitrises.map { Ecole.libelleMaitrise($0) }).count, Ecole.maitrises.count)
    }

    func testLEquipeSeTrieParFonctionEtDitQuiEstEnPoste() {
        let a = MembreEquipeClasse(id: "m1", userId: "u1", fonction: "atsem", du: "2026-09-01")
        let t = MembreEquipeClasse(id: "m2", userId: "u2", fonction: "titulaire", du: "2026-09-01", au: "2027-06-30")
        let r = MembreEquipeClasse(id: "m3", userId: "u3", fonction: "remplacant", du: "2026-12-14", au: "2026-12-18")
        XCTAssertEqual(Ecole.equipeTriee([a, t, r]).map(\.id), ["m2", "m3", "m1"])
        XCTAssertEqual(Ecole.periodeEquipe(a, dateFr: dateFr), "depuis le 01/09/2026")
        XCTAssertEqual(Ecole.periodeEquipe(r, dateFr: dateFr), "du 14/12/2026 au 18/12/2026")
        XCTAssertTrue(Ecole.enPoste(a, jour: "2026-12-19"))
        XCTAssertFalse(Ecole.enPoste(r, jour: "2026-12-19"))
        XCTAssertTrue(Ecole.enPoste(r, jour: "2026-12-18"))
        XCTAssertEqual(Ecole.libelleMembre(t, moi: "u2"), "Enseignant titulaire (vous)")
        XCTAssertEqual(Ecole.libelleMembre(a, moi: "u2"), "ATSEM")
    }

    func testLesClassesEtLeDetailDecodentLaReponseDuReferentiel() async throws {
        let s = FauxServeur([
            "GET /referentiel/mes-classes?jour=2026-12-19&premier_degre=true": (200, #"[{"id":"c1","annee_id":"a1","code":"CE1-A","libelle":"CE1 A","niveau":"CE1","effectif":24,"professeur_principal_id":null}]"#),
            "GET /referentiel/classes/c1?jour=2026-12-19": (200, #"{"classe":{"id":"c1","annee_id":"a1","code":"CE1-A","libelle":"CE1 A","niveau":"CE1","effectif":2},"jour":"2026-12-19","eleves":[{"id":"e1","nom":"Durand","prenom":"Léo","ine":null,"date_naissance":"2019-05-04","status":"actif"}],"services":[],"groupes":[]}"#),
        ])
        let c = client(s)
        let classes = try await c.mesClassesEcole("2026-12-19")
        XCTAssertEqual(Ecole.titreClasse(classes[0]), "CE1 A")
        let d = try await c.classeEcole("c1", jour: "2026-12-19")
        XCTAssertEqual(d.classe.anneeId, "a1")
        XCTAssertEqual(Ecole.nomEleve(d.eleves ?? [], "e1"), "Léo Durand")
    }

    let appelJson = #"{"id":"p1","classe_id":"c1","jour":"2026-12-19","demi_journee":"matin","cloture":false,"lignes":[{"eleve_id":"e1","statut":"retard","heure_arrivee":"08:35:00","motif":"inconnu"},{"eleve_id":"e2","statut":"absent","heure_arrivee":null,"motif":"maladie"}],"attendus":["e1","e2","e3"]}"#

    func testLAppelSOuvreSeSaisitSeClotureEtSeRouvreAvecLesBonsCorps() async throws {
        let s = FauxServeur([
            "POST /ecoles/appels": (200, appelJson),
            "POST /ecoles/appels/p1/lignes": (200, appelJson),
            "POST /ecoles/appels/p1/cloturer": (200, appelJson.replacingOccurrences(of: "\"cloture\":false", with: "\"cloture\":true")),
            "POST /ecoles/appels/p1/rouvrir": (200, appelJson),
        ])
        let c = client(s)
        let appel = try await c.ouvrirAppelEcole(classeId: "c1", jour: "2026-12-19", demiJournee: "matin")
        XCTAssertEqual(appel.attendusListe, ["e1", "e2", "e3"])
        let saisies = Ecole.saisiesDepuis(appel)
        XCTAssertEqual(saisies["e1"], SaisieAppel(statut: "retard", heure: "08:35", motif: "inconnu"))
        XCTAssertEqual(saisies["e2"], SaisieAppel(statut: "absent", heure: "", motif: "maladie"))
        _ = try await c.saisirAppelEcole("p1", lignes: Ecole.lignesAEnvoyer(Ecole.toutPresent(appel.attendusListe, saisies)))
        let clos = try await c.cloturerAppelEcole("p1")
        XCTAssertTrue(clos.estCloture)
        _ = try await c.rouvrirAppelEcole("p1", motif: "erreur_saisie")
        let ouvrir = try corps(s.recues[0])
        XCTAssertEqual(ouvrir["classe_id"] as? String, "c1")
        XCTAssertEqual(ouvrir["demi_journee"] as? String, "matin")
        let lignes = try corps(s.recues[1])["lignes"] as! [[String: Any]]
        XCTAssertEqual(lignes.count, 3)
        XCTAssertEqual(lignes[0]["heure_arrivee"] as? String, "08:35:00")
        XCTAssertNil(lignes[0]["motif"])
        XCTAssertEqual(lignes[1]["motif"] as? String, "maladie")
        XCTAssertEqual(lignes[2]["statut"] as? String, "present")
        XCTAssertEqual(try corps(s.recues[3])["motif"] as? String, "erreur_saisie")
        XCTAssertTrue(s.recues.allSatisfy { $0.entetes["Idempotency-Key"] == "cle-neuve" })
    }

    func testLeCahierJournalSeLitVideSEcritEnPutEtSeVise() async throws {
        let page = #"{"id":"j1","classe_id":"c1","jour":"2026-12-19","visee":false,"entrees":[{"rang":2,"demi_journee":"matin","domaine":"eps","contenu":"Course"},{"rang":1,"demi_journee":"matin","domaine":"francais","contenu":"Dictée"}]}"#
        let s = FauxServeur([
            "GET /ecoles/classes/c1/cahier-journal/2026-12-18": (200, "null"),
            "GET /ecoles/classes/c1/cahier-journal/2026-12-19": (200, page),
            "PUT /ecoles/classes/c1/cahier-journal/2026-12-19": (200, page),
            "POST /ecoles/cahier-journal/j1/viser": (200, page.replacingOccurrences(of: "\"visee\":false", with: "\"visee\":true")),
        ])
        let c = client(s)
        let vide = try await c.cahierJournal(classeId: "c1", jour: "2026-12-18")
        XCTAssertNil(vide)
        XCTAssertEqual(Ecole.resumeCahier(nil), "Aucune page pour ce jour.")
        let p = try await c.cahierJournal(classeId: "c1", jour: "2026-12-19")
        XCTAssertEqual(Ecole.editionDepuis(p).map(\.contenu), ["Dictée", "Course"])
        _ = try await c.ecrireCahierJournal(classeId: "c1", jour: "2026-12-19", entrees: Ecole.entreesAEnvoyer(Ecole.editionDepuis(p)))
        let entrees = try corps(s.recues.last!)["entrees"] as! [[String: Any]]
        XCTAssertEqual(entrees.map { $0["contenu"] as? String }, ["Dictée", "Course"])
        XCTAssertEqual(entrees[0]["demi_journee"] as? String, "matin")
        let vise = try await c.viserCahierJournal("j1")
        XCTAssertTrue(vise.estVisee)
        XCTAssertEqual(Ecole.resumeCahier(p), "2 entrées · à viser par la direction.")
    }

    func testLeLivretSeLitSePositionneSApprecieEtSeVise() async throws {
        let livret = #"{"eleve_id":"e1","annee_id":"a1","periode":"T1","domaines_attendus":["francais","mathematiques"],"positions":[{"domaine":"francais","maitrise":"atteints"}],"appreciation":null,"vise":false}"#
        let base = "/ecoles/livret/a1/e1/T1"
        let s = FauxServeur([
            "GET \(base)": (200, livret),
            "PUT \(base)/positions": (200, livret),
            "PUT \(base)/appreciation": (200, livret.replacingOccurrences(of: "\"appreciation\":null", with: "\"appreciation\":\"Bon début\"")),
            "POST \(base)/viser": (200, livret.replacingOccurrences(of: "\"vise\":false", with: "\"vise\":true")),
        ])
        let c = client(s)
        let l = try await c.livretEcole(annee: "a1", eleve: "e1", periode: "T1")
        var choix = Ecole.choixDepuis(l)
        XCTAssertEqual(choix, ["francais": "atteints"])
        choix["mathematiques"] = "depasses"
        _ = try await c.positionnerLivretEcole(annee: "a1", eleve: "e1", periode: "T1", positions: Ecole.positionsAEnvoyer(l.domaines, choix))
        let positions = try corps(s.recues.last!)["positions"] as! [[String: Any]]
        XCTAssertEqual(positions.map { $0["domaine"] as? String }, ["francais", "mathematiques"])
        let a = try await c.apprecierLivretEcole(annee: "a1", eleve: "e1", periode: "T1", appreciation: "Bon début")
        XCTAssertEqual(a.appreciation, "Bon début")
        XCTAssertEqual(try corps(s.recues.last!)["appreciation"] as? String, "Bon début")
        let v = try await c.viserLivretEcole(annee: "a1", eleve: "e1", periode: "T1")
        XCTAssertTrue(v.estVise)
    }

    func testLEquipeDecodeLaReponseDuServeur() async throws {
        let s = FauxServeur(["GET /ecoles/classes/c1/equipe": (200, #"[{"id":"m1","user_id":"u1","fonction":"titulaire","du":"2026-09-01","au":null},{"id":"m2","user_id":"u2","fonction":"atsem","du":"2026-09-01","au":"2027-06-30"}]"#)])
        let e = try await client(s).equipeClasseEcole("c1")
        XCTAssertEqual(e.count, 2)
        XCTAssertNil(e[0].au)
        XCTAssertEqual(Ecole.libelleFonction(e[1].fonction), "ATSEM")
    }

    func testUnRefusDuServeurEstRemonte() async {
        let s = FauxServeur(["POST /ecoles/appels": (403, "interdit")])
        do {
            _ = try await client(s).ouvrirAppelEcole(classeId: "c1", jour: "2026-12-19", demiJournee: "matin")
            XCTFail("403 attendu")
        } catch ErreurApi.interdit {
        } catch {
            XCTFail("403 attendu, reçu \(error)")
        }
    }

    func testRetardsDuTableauEtBilanDeCycle() {
        let c = { (m: String, a: String) in ClasseTableau(classeId: "c", libelle: "CP", effectif: 20, matin: m, apresMidi: a) }
        XCTAssertEqual(Ecole.resumeRetards([c("fait", "a_faire")]), "Aucun appel en retard.")
        XCTAssertEqual(Ecole.resumeRetards([c("en_retard", "en_retard")]), "2 appels en retard.")
        XCTAssertEqual(Ecole.libellePeriode("BF"), "Bilan de fin de cycle")
    }
}
