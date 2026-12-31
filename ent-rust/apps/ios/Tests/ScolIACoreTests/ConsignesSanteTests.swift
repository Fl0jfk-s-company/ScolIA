import XCTest
@testable import ScolIACore

/// Consignes de santé du jour (socle 34, SAN-202) : miroir de `ConsignesSanteTest.kt`.
final class ConsignesSanteTests: XCTestCase {
    private let liste = """
    {"audience":"professeurs","jour":"2026-10-05","masques":1,"eleves":[
      {"eleve_id":"e1","nom":"Durand","prenom":"Lina","classe":"5B",
       "consignes":[{"id":"c1","eleve_id":"e1","code":"x","libelle":"Laisser sortir boire","audiences":["professeurs"],"du":"2026-09-01"}],
       "trousses":[{"id":"t1","lieu":"Infirmerie","etat":"manquante"}]}]}
    """

    func testLectureDeLaListe() throws {
        let d = JSONDecoder()
        d.keyDecodingStrategy = .convertFromSnakeCase
        let l = try d.decode(ConsignesDuJour.self, from: Data(liste.utf8))
        let e = try XCTUnwrap(l.eleves?.first)
        XCTAssertEqual(ConsignesSante.nom(e), "Lina Durand · 5B")
        XCTAssertEqual(ConsignesSante.detail(e), "Laisser sortir boire\nTrousse : Infirmerie (manquante)")
        XCTAssertEqual(ConsignesSante.masques(l.masques ?? 0), "1 autre(s) élève(s) : voir l'infirmerie.")
        XCTAssertNil(ConsignesSante.masques(0))
    }

    func testListesProposeesSelonLesDroits() {
        let prof = ConsignesSante.audiences([Droit(action: "contraintes.lire", portee: "mes_classes")], enseigne: true)
        XCTAssertEqual(prof.map(\.code), ["professeurs"])
        let cantine = ConsignesSante.audiences([Droit(action: "repas.scanner", portee: "etablissement")], enseigne: false)
        XCTAssertEqual(cantine.map(\.code), ["restauration"])
        XCTAssertEqual(ConsignesSante.audiences([], enseigne: false).map(\.code), ["aesh"])
    }
}
