import XCTest
@testable import ScolIACore

/// Fiche élève allégée (socle 2, E10), miroir de `FicheEleveTest.kt`.
final class FicheEleveTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func dateFr(_ j: String) -> String { j.split(separator: "-").reversed().joined(separator: "/") }

    func testLaListeDecodeEtEncodeLaRecherche() async throws {
        let s = FauxServeur(["GET /eleves/liste?q=L%C3%A9a%20D&limite=30&decalage=0": (200, """
            {"eleves":[{"id":"e1","prenom":"Léa","nom":"Durand","classe":"5A","statut":"actif"},{"id":"e2","prenom":"Hugo","nom":"Martin","classe":null,"statut":"sorti"}],
             "total":2,"decalage":0,"limite":30,"tronque":false,"portee":"perimetre","classes":["5A"],"champ_futur":1}
            """)])
        let l = try await client(s).listerEleves(" Léa D ")
        XCTAssertEqual(l.eleves.count, 2)
        XCTAssertEqual(FicheEleve.nomComplet(l.eleves[0]), "Léa Durand")
        XCTAssertNil(l.eleves[1].classe)
        XCTAssertEqual(FicheEleve.libelleStatut(l.eleves[1].statut), "Sorti")
        XCTAssertEqual(FicheEleve.resume(l), "2 élèves")
        XCTAssertFalse(FicheEleve.encore(l))
    }

    func testLaFicheNePorteAucunIdentifiantNiEtatCivil() async throws {
        let s = FauxServeur(["GET /eleves/e1": (200, """
            {"id":"e1","nom":"Durand","prenom":"Léa","ine":"123456789AB","sexe":"F","date_naissance":"2012-03-04","numero_badge":"B-9",
             "redoublant":false,"status":"actif","classe":"5A","regime":"demi-pensionnaire","mef":"10010012110","site":"Collège","masques":[]}
            """)])
        let f = try await client(s).ficheEleve("e1")
        XCTAssertEqual(f.classe, "5A")
        XCTAssertEqual(f.regime, "demi-pensionnaire")
        // Minimisation : le type n'a pas de champ pour ces données.
        let champs = Set(Mirror(reflecting: f).children.compactMap(\.label))
        XCTAssertEqual(champs, ["id", "nom", "prenom", "status", "classe", "regime", "site"])
    }

    func testLaSyntheseOrdonneLesPastillesAlerteDAbord() async throws {
        let s = FauxServeur(["GET /eleves/e1/synthese": (200, """
            {"eleve_id":"e1","pastilles":[
              {"code":"mobilite","domaine":"x","libelle":"Mobilité","icone":"i","gravite":"information","valeur_code":"sortie"},
              {"code":"pai","domaine":"sante","libelle":"PAI en cours","icone":"i","gravite":"alerte","valeur_date":"2027-06-30","du":"2026-09-01"}],
             "tuiles":[{"domaine":"sante","libelle":"Santé","rang":1,"etat":"masquee","raison":"droit_manquant","pastilles":[]}]}
            """)])
        let o = FicheEleve.ordonnees(try await client(s).syntheseEleve("e1").pastilles)
        XCTAssertEqual(o.map(\.code), ["pai", "mobilite"])
        XCTAssertEqual(FicheEleve.echeance(o[0], dateFr: dateFr), "jusqu'au 30/06/2027")
        XCTAssertNil(FicheEleve.echeance(o[1], dateFr: dateFr))
        XCTAssertEqual(FicheEleve.libelleGravite("autre"), "autre")
    }

    func testLaRechercheExigeDeuxCaracteresOuRien() {
        XCTAssertTrue(FicheEleve.termeRecevable(""))
        XCTAssertTrue(FicheEleve.termeRecevable("   "))
        XCTAssertFalse(FicheEleve.termeRecevable("a"))
        XCTAssertFalse(FicheEleve.termeRecevable(" a "))
        XCTAssertTrue(FicheEleve.termeRecevable("Lé"))
    }

    func testLaPaginationSeLitDansLeResume() {
        let l = EleveListe(eleves: (0..<30).map { EleveLigne(id: "e\($0)", prenom: "P", nom: "N") }, total: 75, decalage: 0, limite: 30)
        XCTAssertTrue(FicheEleve.encore(l))
        XCTAssertEqual(FicheEleve.resume(l), "30 sur 75 : précisez la recherche ou chargez la suite.")
        let derniere = EleveListe(eleves: (0..<15).map { EleveLigne(id: "f\($0)", prenom: "P", nom: "N") }, total: 75, decalage: 60, limite: 30)
        XCTAssertFalse(FicheEleve.encore(derniere))
        XCTAssertEqual(FicheEleve.resume(derniere), "75 élèves")
        XCTAssertEqual(FicheEleve.resume(EleveListe()), "Aucun élève.")
    }
}
