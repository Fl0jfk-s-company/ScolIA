import XCTest
@testable import ScolIACore

/// Saisies hors ligne : session expirée puis reconnexion, sans jamais passer sous le compte d'une autre personne.
final class SaisiesEnAttenteTests: XCTestCase {
    private let moi = "a|u1"
    private let autre = "a|u2"

    /// Saisit, laisse la session expirer, connecte une autre personne, puis revient (appli relancée).
    private func expirationPuisRetour(_ noter: (inout SaisiesEnAttente) -> Void, _ compter: (SaisiesEnAttente) -> Int) {
        let magasin = CacheMemoire()
        var s = SaisiesEnAttente(magasin: magasin)
        s.ouvrir(moi)
        noter(&s)
        let attendu = compter(s)
        XCTAssertGreaterThan(attendu, 0)
        s.fermer()
        XCTAssertEqual(compter(s), 0)
        s.ouvrir(autre)
        XCTAssertEqual(compter(s), 0, "rien de la personne précédente")
        s.fermer()
        s.ouvrir(moi)
        XCTAssertEqual(compter(s), attendu)
        var relancee = SaisiesEnAttente(magasin: magasin)
        relancee.ouvrir(moi)
        XCTAssertEqual(compter(relancee), attendu)
        relancee.abandonner()
        var apres = SaisiesEnAttente(magasin: magasin)
        apres.ouvrir(moi)
        XCTAssertEqual(compter(apres), 0, "la déconnexion voulue supprime")
    }

    @MainActor func testRetirerUnEtablissementGardeLesAutres() {
        let magasin = CacheMemoire()
        var s = SaisiesEnAttente(magasin: magasin)
        for qui in ["a|u1", "a|u2", "b|u3"] {
            s.ouvrir(qui)
            _ = s.appel.noter(appelId: "a1", eleveId: "e1", etat: "absent", versionBase: nil)
            s.enregistrerAppel()
        }
        // Le comptoir du CDI partage le magasin : compté et retiré avec l'établissement, gardé chez l'autre.
        for p in ["a|u1", "b|u3"] {
            _ = FileComptoir(magasin: magasin, proprietaire: { p }).ajouter(OperationComptoir(cle: "k", genre: "retour", code: "L1", jeton: nil))
        }
        XCTAssertEqual(s.nbDe("a"), 3)
        s.retirer("a")
        XCTAssertEqual(s.nbDe("a"), 0)
        XCTAssertEqual(s.nbDe("b"), 2)
        XCTAssertEqual(s.proprietaire, "b|u3")
        XCTAssertEqual(s.appel.nbEnAttente(), 1)
    }

    @MainActor func testSeConnecterNEcritRienEtLeComptoirSeulEstCompte() {
        let magasin = CacheMemoire()
        var s = SaisiesEnAttente(magasin: magasin)
        s.ouvrir("a|u1")
        s.enregistrerAppel()
        XCTAssertNil(magasin.lire(ProprietairesSaisies.cle), "aucune écriture tant que rien n'est saisi")
        _ = FileComptoir(magasin: magasin, proprietaire: { "a|u1" }).ajouter(OperationComptoir(cle: "k", genre: "retour", code: "L1", jeton: nil))
        XCTAssertEqual(s.nbDe("a"), 1)
        s.retirer("a")
        XCTAssertEqual(s.nbDe("a"), 0)
    }

    func testAppelDeClasse() {
        expirationPuisRetour({ s in
            _ = s.appel.noter(appelId: "a1", eleveId: "e1", etat: "absent", versionBase: nil)
            s.enregistrerAppel()
        }, { $0.appel.nbEnAttente() })
    }

    func testRetenues() {
        expirationPuisRetour({ s in
            s.retenue.noter("s1", PointerRetenueBody(lignes: [PointageRetenue(punitionId: "p1", presence: "present")]))
            s.enregistrerRetenue()
        }, { $0.retenue.nbEnAttente() })
    }

    func testAppelsDeVoyage() {
        expirationPuisRetour({ s in
            _ = s.voyage.noter(sortieId: "sortie", etapeId: "etape", presents: ["p1"])
            s.enregistrerVoyage()
        }, { $0.voyage.nbEnAttente() })
    }

    func testAppelDeNuitEtExamen() {
        expirationPuisRetour({ s in
            s.nuit.noter(PointageEnAttente(appel: "n1", eleve: "e1", marque: "present", a: "2027-01-01T21:00:00Z"))
            s.enregistrerNuit()
        }, { $0.nuit.enAttente().count })
        expirationPuisRetour({ s in
            s.examen.noter(GesteExamen(salle: "se1", candidat: "c1", statut: "present", le: "2027-01-01T08:00:00Z"))
            s.enregistrerExamen()
        }, { $0.examen.enAttente().count })
    }
}
