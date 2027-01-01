import Foundation

// Comptoir du CDI hors ligne (socle 45, lot BIB9, CDI-258), miroir de `CdiFileComptoir.kt` : pendant une coupure, les
// prêts et les retours sont gardés sur l'appareil (fichier protégé, effacé à la déconnexion), au plus trois jours, chacun
// avec sa clé d'idempotence. Le serveur décide à l'envoi ; un refus devient un conflit montré au comptoir. Le jeton de la
// carte n'est gardé que jusqu'à l'envoi du prêt et n'est jamais affiché.

public struct OperationComptoir: Codable, Equatable, Sendable {
    public let cle: String
    /// `pret` ou `retour`.
    public let genre: String
    public let code: String
    public let jeton: String?
    public let saisie: Date

    public init(cle: String, genre: String, code: String, jeton: String?, saisie: Date = Date()) {
        self.cle = cle; self.genre = genre; self.code = code; self.jeton = jeton; self.saisie = saisie
    }
}

public struct ConflitComptoir: Codable, Equatable, Sendable {
    public let genre: String
    public let code: String
    public let message: String
}

public struct EtatFileComptoir: Codable, Equatable, Sendable {
    public var attente: [OperationComptoir] = []
    public var conflits: [ConflitComptoir] = []
    public init() {}
}

@MainActor
public final class FileComptoir {
    public static let maximum = 200
    public static let duree: TimeInterval = 3 * 24 * 60 * 60
    private static let cle = "cdi-file-comptoir"

    private let cache: Cache
    private let maintenant: () -> Date
    private var envoiEnCours = false

    public init(cache: Cache, maintenant: @escaping () -> Date = { Date() }) {
        self.cache = cache
        self.maintenant = maintenant
    }

    public func etat() -> EtatFileComptoir {
        guard let e = cache.lire(Self.cle) else { return EtatFileComptoir() }
        if e.echue(maintenant()) {
            cache.effacer(Self.cle)
            return EtatFileComptoir()
        }
        return (try? JSONDecoder().decode(EtatFileComptoir.self, from: e.json)) ?? EtatFileComptoir()
    }

    private func garder(_ etat: EtatFileComptoir) {
        if etat.attente.isEmpty && etat.conflits.isEmpty {
            cache.effacer(Self.cle)
            return
        }
        guard let json = try? JSONEncoder().encode(etat) else { return }
        let t = maintenant()
        cache.ecrire(Self.cle, EntreeCache(json: json, horodatage: t, expire: t.addingTimeInterval(Self.duree), plafond: Self.duree))
    }

    /// `false` : la file est pleine, rien n'a été gardé.
    public func ajouter(_ op: OperationComptoir) -> Bool {
        var e = etat()
        if e.attente.count >= Self.maximum { return false }
        e.attente.append(op)
        garder(e)
        return true
    }

    private func retirer(_ cle: String, _ conflit: ConflitComptoir?) {
        var e = etat()
        e.attente.removeAll { $0.cle == cle }
        if let c = conflit { e.conflits.append(c) }
        garder(e)
    }

    public func oublierConflits() {
        var e = etat()
        e.conflits = []
        garder(e)
    }

    /// Envoie dans l'ordre de saisie ; s'arrête à la première issue incertaine, qui reste en attente.
    public func synchroniser(_ envoyer: (OperationComptoir) async throws -> Void) async throws -> EtatFileComptoir {
        if envoiEnCours { return etat() }
        envoiEnCours = true
        defer { envoiEnCours = false }
        for op in etat().attente {
            do {
                try await envoyer(op)
                retirer(op.cle, nil)
            } catch let e as ErreurApi {
                switch e {
                case .nonAuthentifie, .appliTropAncienne: throw e
                default: break
                }
                if ClesIntention.incertaine(e) { break }
                retirer(op.cle, ConflitComptoir(genre: op.genre, code: op.code, message: e.localizedDescription))
            }
        }
        return etat()
    }

    public static func libelle(_ op: OperationComptoir) -> String {
        "\(op.genre == "pret" ? "Prêt" : "Retour") de \(op.code)"
    }

    public static func libelleConflit(_ c: ConflitComptoir) -> String {
        "\(c.genre == "pret" ? "Prêt" : "Retour") de \(c.code) : \(c.message)"
    }
}

public extension ApiClient {
    /// Envoi d'une opération gardée, avec la clé d'origine.
    func envoyerOperationComptoir(_ op: OperationComptoir) async throws {
        if op.genre == "pret" {
            _ = try await ouvrirPretCdi(OuvrirPretCdiBody(jeton: op.jeton ?? "", codeBarres: op.code), cle: op.cle)
        } else {
            _ = try await retourCdi(op.code, cle: op.cle)
        }
    }
}
