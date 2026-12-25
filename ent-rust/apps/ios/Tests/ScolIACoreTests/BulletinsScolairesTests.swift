import XCTest
@testable import ScolIACore

/// Bulletins scolaires de l'enfant, côté famille (socle 23, lecture seule), miroir de `BulletinsScolairesTest.kt`.
final class BulletinsScolairesTests: XCTestCase {
    func client(_ s: FauxServeur) -> ApiClient {
        ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" }, nouvelleCle: { "cle-neuve" })
    }

    func me(_ role: String, eleve: String? = nil) -> Me {
        Me(userId: "u", email: "x", etablissementId: "e", role: role, eleveId: eleve, passkeyCount: 1, portee: "complete")
    }

    let liste = """
    [{"id":"b1","eleve_id":"e1","periode_id":"p1","version":1,"statut":"publie","publie_le":"2026-01-15T08:00:00Z"},
     {"id":"b2","eleve_id":"e1","periode_id":"p2","version":2,"statut":"publie","publie_le":"2026-04-20T08:00:00Z","motif":"Correction"}]
    """

    let detail = """
    {"bulletin":{"id":"b2","periode_id":"p2","version":2,"statut":"publie","publie_le":"2026-04-20T08:00:00Z"},
     "contenu":{"eleve_nom":"Durand","eleve_prenom":"Léa","classe":"2nde A","periode_libelle":"2e trimestre","lignes":[
       {"matiere":"Français","coef":4.0,"moyenne":12.5,"moyenne_classe":11.0,"appreciation":"Bon travail"},
       {"matiere":"Arts","coef":1.0,"moyenne":null,"moyenne_classe":null,"appreciation":null}],
       "moyenne_generale":12.5,"moyenne_generale_classe":11.25,"appreciation_generale":"Très bien",
       "conseil":{"appreciation":"Félicitations","mention":"Compliments","avis_orientation":null},
       "absences":3,"absences_non_justifiees":1,"retards":2}}
    """

    func testModulePourLaFamilleEtLEleve() {
        XCTAssertTrue(Capacites.espace(me: me("parent"), droits: []).contient(.bulletins))
        XCTAssertTrue(Capacites.espace(me: me("eleve", eleve: "el1"), droits: []).contient(.bulletins))
        XCTAssertFalse(Capacites.espace(me: me("prof"), droits: [Droit(action: "cahier.ecrire", portee: "mes_classes")]).contient(.bulletins))
    }

    func testListeOrdreEtTitres() async throws {
        let s = FauxServeur(["GET /evaluations/eleves/e1/bulletins": (200, liste)])
        let l = BulletinsScolaires.ordonner(try await client(s).bulletinsEleve("e1"))
        XCTAssertEqual(l.map(\.id), ["b2", "b1"])
        XCTAssertEqual(BulletinsScolaires.titre(l[0]), "Bulletin (version 2)")
        XCTAssertEqual(BulletinsScolaires.titre(l[1]), "Bulletin")
        XCTAssertEqual(BulletinsScolaires.detail(l[0]), "Publié le 20/04/2026")
    }

    func testPdfEnOctets() async throws {
        XCTAssertEqual(BulletinsScolaires.pdf("b2"), "/evaluations/bulletins/b2/pdf")
        let s = FauxServeur(["GET /evaluations/bulletins/b2/pdf": (200, "%PDF-1.4")])
        let d = try await client(s).bulletinPdf("b2")
        XCTAssertTrue(CoffreDocuments.estPdf(d))
    }

    func testDetailEtSynthese() async throws {
        let s = FauxServeur(["GET /evaluations/bulletins/b2": (200, detail)])
        let d = try await client(s).detailBulletin("b2")
        let lignes = d.contenu.lignes ?? []
        XCTAssertEqual(BulletinsScolaires.ligne(lignes[0]), "12,5 · classe 11 · coef. 4")
        XCTAssertEqual(BulletinsScolaires.ligne(lignes[1]), "— · coef. 1")
        XCTAssertEqual(BulletinsScolaires.synthese(d.contenu), [
            "Moyenne générale : 12,5 (classe 11,25)",
            "Absences : 3 dont 1 non justifiées · retards : 2",
            "Appréciation générale : Très bien",
            "Mention : Compliments",
            "Conseil de classe : Félicitations",
        ])
        XCTAssertEqual(BulletinsScolaires.note(nil), "—")
    }

    func testPresentationChoisieParLEtablissement() async throws {
        let json = """
        {"bulletin":{"id":"b3","periode_id":"p2","version":1,"statut":"publie"},
         "contenu":{"lignes":[{"matiere":"Français","coef":4.0,"moyenne":12.5,"professeur":"M. Roux","evolution":-0.5}],
           "retards":2,"presentation":{"coefficients":false,"moyenne_generale":false,"absences":false,"retards":true,"rang":3,"effectif_classe":24}}}
        """
        let s = FauxServeur(["GET /evaluations/bulletins/b3": (200, json)])
        let c = try await client(s).detailBulletin("b3").contenu
        let l = try XCTUnwrap(c.lignes?.first)
        XCTAssertEqual(BulletinsScolaires.matiere(l), "Français (M. Roux)")
        XCTAssertEqual(BulletinsScolaires.ligne(l, c.presentation), "12,5 (−0,5)")
        XCTAssertEqual(BulletinsScolaires.synthese(c), ["Rang : 3 sur 24", "Retards : 2"])
    }

    func testRubriquesVidesAbsentesEtRempliesLisibles() {
        XCTAssertEqual(BulletinsScolaires.rubriques(RubriquesBulletin()), [])
        let r = RubriquesBulletin(stages: [StageBulletin(du: "2026-11-09", au: "2026-11-13", lieu: "Atelier")], attestations: ["ASSR 2"])
        XCTAssertEqual(BulletinsScolaires.rubriques(r), ["Stage du 09/11/2026 au 13/11/2026 : Atelier", "Attestation : ASSR 2"])
    }

    func testDemandeDExplication() async throws {
        XCTAssertNil(BulletinsScolaires.composer(cible: "mention", matiere: "", message: "   "))
        XCTAssertNil(BulletinsScolaires.composer(cible: "mention", matiere: "", message: String(repeating: "x", count: 1001)))
        let c = try XCTUnwrap(BulletinsScolaires.composer(cible: "inconnue", matiere: " Français ", message: " Pourquoi ? "))
        XCTAssertEqual(c, SaisieDemandeExplication(cible: "autre", matiere: "Français", message: "Pourquoi ?"))
        XCTAssertNil(BulletinsScolaires.composer(cible: "mention", matiere: "  ", message: "ok")?.matiere)
        let rep = #"{"id":"d1","bulletin_id":"b2","eleve_id":"e1","cible":"appreciation","matiere":"Français","message":"Pourquoi ?","etat":"repondue","reponse":"Voici.","repondu_le":null,"cree_le":"2026-04-21T08:00:00Z"}"#
        let s = FauxServeur([
            "GET /evaluations/bulletins/b2/demandes": (200, "[\(rep)]"),
            "POST /evaluations/bulletins/b2/demandes": (200, rep),
        ])
        let l = try await client(s).demandesBulletin("b2")
        XCTAssertEqual(BulletinsScolaires.etat(l[0]), "Réponse reçue")
        XCTAssertEqual(BulletinsScolaires.intitule(l[0]), "Une appréciation · Français")
        let d = try await client(s).demanderExplication("b2", c)
        XCTAssertEqual(d.id, "d1")
    }
}
