import XCTest
@testable import ScolIACore

/// Contrat d'un module mobile : ses fixtures vivent dans `contrat/mobile/<module>/<cas>.json` (forme `{route, statut, corps}`,
/// produites par le banc serveur) et ses routes dans `routes.d/<module>.txt`. Miroir de `ContratModule.kt` : joue chaque fixture
/// avec la vraie méthode du client, vérifie la route appelée (celle de la fixture, présente dans la liste blanche) et refuse
/// une fixture sans cas ou un cas sans fixture.
private final class ServeurUnique: Transport, @unchecked Sendable {
    let statut: Int
    let corps: Data
    var recues: [RequeteHttp] = []
    init(statut: Int, corps: Data) { self.statut = statut; self.corps = corps }
    func executer(_ r: RequeteHttp) async throws -> ReponseHttp {
        recues.append(r)
        return ReponseHttp(statut: statut, corps: corps)
    }
}

enum ContratModule {
    static func verifier(_ module: String, cas: [String: @Sendable (ApiClient) async throws -> Void]) async throws {
        let dossier = ContratMb2Tests.dossier.appendingPathComponent(module)
        let fichiers = try FileManager.default.contentsOfDirectory(at: dossier, includingPropertiesForKeys: nil)
            .filter { $0.pathExtension == "json" }.sorted { $0.lastPathComponent < $1.lastPathComponent }
        let liste = try ContratMb2Tests.routes()
        var echecs: [String] = []
        var vus = Set<String>()
        for f in fichiers {
            let nom = f.deletingPathExtension().lastPathComponent
            vus.insert(nom)
            guard let appel = cas[nom] else {
                echecs.append("\(module)/\(nom) : fixture sans cas")
                continue
            }
            let objet = try XCTUnwrap(try JSONSerialization.jsonObject(with: Data(contentsOf: f)) as? [String: Any])
            let statut = try XCTUnwrap(objet["statut"] as? Int)
            let route = try XCTUnwrap(objet["route"] as? String)
            let corps: Data
            if let c = objet["corps"], !(c is NSNull) {
                corps = try JSONSerialization.data(withJSONObject: c, options: [.fragmentsAllowed])
            } else {
                corps = Data()
            }
            let serveur = ServeurUnique(statut: statut, corps: corps)
            let client = ApiClient(baseURL: FauxServeur.base, transport: serveur, jeton: { "jeton" }, appli: "ios/1.4.2 (build 142)", nouvelleCle: { "cle-contrat" })
            do {
                try await appel(client)
            } catch {
                echecs.append("\(module)/\(nom) : réponse non décodée (\(error))")
                continue
            }
            guard serveur.recues.count == 1, let r = serveur.recues.first else {
                echecs.append("\(module)/\(nom) : \(serveur.recues.count) requêtes au lieu d'une")
                continue
            }
            let l = ContratMb2Tests.ligne(r)
            if !ContratMb2Tests.correspond(ContratMb2Tests.gabaritVersRegex(route), l) {
                echecs.append("\(module)/\(nom) : le client appelle \(l) alors que la fixture vient de \(route)")
            }
            if !liste.contains(where: { ContratMb2Tests.correspond($0, l) }) { echecs.append("\(module)/\(nom) : \(l) hors de la liste blanche (routes.txt, routes.d)") }
        }
        for nom in Set(cas.keys).subtracting(vus).sorted() { echecs.append("\(module)/\(nom) : cas sans fixture") }
        XCTAssertTrue(echecs.isEmpty, "contrat mobile rompu côté Swift :\n  " + echecs.joined(separator: "\n  "))
    }
}
