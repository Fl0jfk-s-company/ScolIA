import XCTest
@testable import ScolIACore

/// Miroir de `DonneesCapturesTest.kt` : les données d'essai des captures (`ent-rust/apps/captures`) doivent se décoder,
/// sinon l'écran d'erreur des captures passerait pour un défaut de l'appli.
final class DonneesCapturesTests: XCTestCase {
    private func forme<T: Decodable>(_ type: T.Type) -> (Data) throws -> Void {
        { donnees in
            let d = JSONDecoder()
            d.keyDecodingStrategy = .convertFromSnakeCase
            _ = try d.decode(T.self, from: donnees)
        }
    }

    func testChaqueDonneeDEssaiSeDecode() throws {
        let formes: [String: (Data) throws -> Void] = [
            "GET /afaire": forme(AFaireListe.self),
            "GET /afaire/files": forme(MesFilesAFaire.self),
            "GET /menus-cantine": forme([MenuCantine].self),
            "GET /portail/langue": forme(Dictionnaire.self),
            "GET /eleves/{id}/repas/calendrier": forme([JourRepas].self),
            "GET /eleves/{id}/repas/jours": forme([JoursRepasEleve].self),
            "GET /repas/mon-repas": forme([MonRepas].self),
            "GET /paiements/mon-porte-monnaie": forme([MonPorteMonnaie].self),
            "GET /finances/famille": forme(EspaceFinancesFamille.self),
            "GET /finances/famille/accord-credit": forme([AccordCredit].self),
            "GET /cdi/moi/places": forme([PlaceCdi].self),
            "GET /cdi/infos": forme(InfosCdi.self),
            "GET /cdi/pret-mobile": forme(ReglagePretMobileCdi.self),
            "GET /cdi/enfants/{id}/retards": forme([String].self),
            "GET /cdi/moi/prets": forme(MesPretsCdi.self),
            "GET /cdi/notices": forme([NoticeCdi].self),
            "GET /internat/eleves/{id}/absences": forme([AbsenceInternat].self),
            "GET /personnels/absences/mes-sollicitations": forme([SollicitationCours].self),
        ]
        // Tests/ScolIACoreTests → apps : 4 niveaux au-dessus du fichier.
        var racine = URL(fileURLWithPath: #filePath)
        for _ in 0..<4 { racine.deleteLastPathComponent() }
        racine.appendPathComponent("captures")
        let fichiers = (FileManager.default.enumerator(at: racine, includingPropertiesForKeys: nil)?.allObjects as? [URL] ?? [])
            .filter { $0.pathExtension == "json" }
        XCTAssertGreaterThan(fichiers.count, 20, "données des captures introuvables : \(racine.path)")
        for f in fichiers {
            let o = try XCTUnwrap(JSONSerialization.jsonObject(with: Data(contentsOf: f)) as? [String: Any], f.lastPathComponent)
            let route = try XCTUnwrap(o["route"] as? String, f.lastPathComponent)
            guard let decoder = formes[route] else {
                // Les versions longues d'écrans couverts par le contrat gardent la forme de la fixture dorée.
                if f.deletingLastPathComponent().lastPathComponent != "long" { XCTFail("forme inconnue pour \(route)") }
                continue
            }
            let corps = try JSONSerialization.data(withJSONObject: XCTUnwrap(o["corps"]), options: [.fragmentsAllowed])
            XCTAssertNoThrow(try decoder(corps), "\(f.deletingLastPathComponent().lastPathComponent)/\(f.lastPathComponent)")
        }
    }
}
