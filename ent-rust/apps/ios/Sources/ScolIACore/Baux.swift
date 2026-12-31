import Foundation

// Baux hors ligne et purge à distance (socle 11, lot MB7), miroir de `Baux.kt`. Avant de garder une lecture, l'appli
// demande un bail : le serveur fixe la fin (l'établissement peut la raccourcir ou interdire), garde l'inventaire et peut
// ordonner l'effacement. Sans réponse, la durée locale prudente de `DureeCache` s'applique.

struct BailSaisie: Encodable {
    let profil: String
    let nb_personnes: Int
}

public struct Bail: Decodable, Identifiable, Sendable {
    public let id: String
    public let profil: String
    public let libelle: String
    public let sensibilite: String
    public let expireLe: String
    public var expire: Date? {
        let f = ISO8601DateFormatter()
        if let d = f.date(from: expireLe) { return d }
        f.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        return f.date(from: expireLe)
    }
}

public struct OrdrePurge: Decodable, Sendable {
    public let id: String
    public let motif: String
}

extension ApiClient {
    public func demanderBail(_ profil: String) async throws -> Bail {
        try decoder(try await envoyer("POST", "/mobile/baux",
                                      corps: try Self.encodeur.encode(BailSaisie(profil: profil, nb_personnes: 0))))
    }
    public func mesBaux() async throws -> [Bail] { try await get("/mobile/baux") }
    public func purgesEnAttente() async throws -> [OrdrePurge] { try await get("/mobile/purges") }
    public func confirmerPurge(_ id: String) async throws {
        _ = try await envoyer("POST", "/mobile/purges/\(seg(id))/confirmation", corps: nil)
    }
}

/// Réponse à « puis-je garder ceci ? ».
public enum Autorisation: Equatable, Sendable {
    case jusqua(Date)
    /// L'établissement interdit cette donnée hors ligne : ne rien garder.
    case interdite
    case inconnue
}

/// Demande et mémorise un bail par profil (au plus une demande par profil tant qu'il n'est pas échu, ou par quart d'heure).
public actor Baux {
    private let client: ApiClient
    private let maintenant: @Sendable () -> Date
    private var memo: [String: (Autorisation, Date)] = [:]
    private static let revoir: TimeInterval = 15 * 60

    public init(client: ApiClient, maintenant: @escaping @Sendable () -> Date = { Date() }) {
        self.client = client
        self.maintenant = maintenant
    }

    public func autorisation(_ chemin: String, cle: String = "") async throws -> Autorisation {
        let profil = Self.profil(chemin)
        let k = "\(cle)|\(profil)"
        let t = maintenant()
        if let m = memo[k], t < m.1 { return m.0 }
        let reponse: Autorisation
        do {
            if let e = try await client.demanderBail(profil).expire { reponse = .jusqua(e) } else { reponse = .inconnue }
        } catch ErreurApi.refus(let statut, _) {
            reponse = statut == 422 ? .interdite : .inconnue
        } catch ErreurApi.nonAuthentifie {
            throw ErreurApi.nonAuthentifie
        } catch is ErreurApi {
            reponse = .inconnue
        }
        var revoir = t.addingTimeInterval(Self.revoir)
        if case .jusqua(let e) = reponse { revoir = min(e, revoir) }
        memo[k] = (reponse, revoir)
        return reponse
    }

    public static func profil(_ chemin: String) -> String {
        let p = chemin.split(separator: "?", maxSplits: 1).first.map(String.init) ?? chemin
        if p.hasPrefix("/appels") { return "appel.jour" }
        if DureeCache.duJour(chemin) { return "edt.jour" }
        if p.hasPrefix("/portail/aujourdhui") { return "aujourdhui.lecture" }
        return "lecture"
    }

    /// Efface d'abord, confirme ensuite (un effacement non confirmé est redemandé). Rend le nombre d'ordres exécutés.
    @MainActor
    public static func executerPurges(_ client: ApiClient, effacerTout: @MainActor () -> Void) async throws -> Int {
        let ordres = try await client.purgesEnAttente()
        if ordres.isEmpty { return 0 }
        effacerTout()
        for o in ordres { try await client.confirmerPurge(o.id) }
        return ordres.count
    }
}
