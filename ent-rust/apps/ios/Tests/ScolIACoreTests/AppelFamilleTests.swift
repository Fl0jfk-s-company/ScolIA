import XCTest
@testable import ScolIACore

/// « Appeler la famille » (socle 4, A11), miroir de `AppelFamilleTest.kt`.
final class AppelFamilleTests: XCTestCase {
    func testJoignablesDecodesAvecLesDeuxNumeros() async throws {
        let json = #"{"motif":"absence","date":"2027-03-08","eleve_majeur":false,"foyer_du_jour_connu":true,"contacts":[{"rang":1,"groupe":"foyer_du_jour","personne_id":"p","nom":"Jean Roy","relation":"père","telephone":"06 00 00 00 01","telephone_2":"06 00 00 00 02","langue":null,"mentions":[],"plages":[]}],"a_ne_pas_appeler":[{"nom":"X","raison":"interdiction"}],"responsables_fermes":false,"contacts_urgence_fermes":true}"#
        let s = FauxServeur(["GET /dossier/eleves/e/joignables?motif=absence": (200, json)])
        let c = ApiClient(baseURL: FauxServeur.base, transport: s, jeton: { "jeton" })
        let j = try await c.joignables("e", motif: AppelFamille.absence)
        XCTAssertEqual(AppelFamille.numeros(j.contacts[0]), ["06 00 00 00 01", "06 00 00 00 02"])
        XCTAssertEqual(AppelFamille.detail(j.contacts[0]), "père · Foyer du jour")
        XCTAssertEqual(AppelFamille.avertissements(j).count, 1)
        XCTAssertFalse(j.aNePasAppeler.isEmpty)
    }
}
