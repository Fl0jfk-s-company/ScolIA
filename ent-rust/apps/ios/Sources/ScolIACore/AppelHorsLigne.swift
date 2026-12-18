import Foundation

// MARK: Appel hors ligne (socle 12, lot AS10) : journal local d'opérations et envoi par lot
// Miroir de `AppelHorsLigne.kt`. Sources : `ent-db/src/assiduite_as10.rs`, route `POST /assiduite/appels/{id}/lot-hors-ligne`.
// Chaque geste est une opération (UUID généré ici) gardée dans un journal local ; au retour du réseau, un lot part en une
// fois. Le serveur applique chaque opération une seule fois, relit les droits, refuse un appel de plus d'un jour et ne réécrit
// jamais une ligne changée entre-temps (`appliquee`, `compatible`, `conflit`, `refusee`). Les conflits se tranchent sur le web.

public struct OperationAppel: Codable, Equatable, Sendable {
    public let operationId: String
    public let eleveId: String
    public let etat: String
    public let minutes: Int?
    public let lieuCode: String?
    public let saisieAppareilLe: String
    public let versionBase: Int?

    public init(operationId: String, eleveId: String, etat: String, minutes: Int? = nil, lieuCode: String? = nil, saisieAppareilLe: String, versionBase: Int? = nil) {
        self.operationId = operationId; self.eleveId = eleveId; self.etat = etat; self.minutes = minutes
        self.lieuCode = lieuCode; self.saisieAppareilLe = saisieAppareilLe; self.versionBase = versionBase
    }
}

public struct ValiderLotBody: Codable, Equatable, Sendable {
    public let confirmeNonPointes: Bool
    public init(confirmeNonPointes: Bool = false) { self.confirmeNonPointes = confirmeNonPointes }
}

public struct LotAppelBody: Codable, Equatable, Sendable {
    public let operations: [OperationAppel]
    public let valider: ValiderLotBody?
    public init(operations: [OperationAppel], valider: ValiderLotBody? = nil) { self.operations = operations; self.valider = valider }
}

public struct ResultatOperationAppel: Codable, Equatable, Sendable {
    public let operationId: String
    public let resultat: String
    public let raisonCode: String?
    public let rejouee: Bool?
    public init(operationId: String, resultat: String, raisonCode: String? = nil, rejouee: Bool? = false) {
        self.operationId = operationId; self.resultat = resultat; self.raisonCode = raisonCode; self.rejouee = rejouee
    }
}

public struct ReponseLotAppel: Codable, Equatable, Sendable {
    public let resultats: [ResultatOperationAppel]?
    public let valide: Bool?
    public init(resultats: [ResultatOperationAppel]? = [], valide: Bool? = false) { self.resultats = resultats; self.valide = valide }
}

/// Bilan d'un envoi, dit à l'écran.
public struct BilanLot: Equatable, Sendable {
    public let envoyees: Int
    public let conflits: Int
    public let refusees: Int
    public let valide: Bool
    public init(envoyees: Int, conflits: Int, refusees: Int, valide: Bool) {
        self.envoyees = envoyees; self.conflits = conflits; self.refusees = refusees; self.valide = valide
    }
}

/// Journal local des opérations d'appel non envoyées. Logique pure (testée hors iOS) ; la persistance chiffrée est celle de
/// l'application (`exporter` / `importer`), effacée à minuit et à la révocation de la session (R-AS32).
public struct JournalAppelHorsLigne: Sendable {
    private var ops: [String: [OperationAppel]] = [:]
    private var ordre: [String] = []
    private let identifiant: @Sendable () -> String
    private let maintenant: @Sendable () -> String

    public init(identifiant: @escaping @Sendable () -> String = { UUID().uuidString.lowercased() },
                maintenant: @escaping @Sendable () -> String = { ISO8601DateFormatter().string(from: Date()) }) {
        self.identifiant = identifiant; self.maintenant = maintenant
    }

    /// Note un geste ; un geste identique au précédent du même élève n'est pas doublé.
    @discardableResult
    public mutating func noter(appelId: String, eleveId: String, etat: String, versionBase: Int?, minutes: Int? = nil, lieuCode: String? = nil) -> OperationAppel {
        if let d = ops[appelId]?.last(where: { $0.eleveId == eleveId }), d.etat == etat, d.minutes == minutes, d.lieuCode == lieuCode { return d }
        let o = OperationAppel(operationId: identifiant(), eleveId: eleveId, etat: etat, minutes: minutes, lieuCode: lieuCode,
                               saisieAppareilLe: maintenant(), versionBase: versionBase)
        if ops[appelId] == nil { ops[appelId] = []; ordre.append(appelId) }
        ops[appelId]?.append(o)
        return o
    }

    public func enAttente(_ appelId: String) -> [OperationAppel] { ops[appelId] ?? [] }
    public func nbEnAttente() -> Int { ops.values.reduce(0) { $0 + $1.count } }
    public func appelsEnAttente() -> [String] { ordre.filter { !(ops[$0] ?? []).isEmpty } }

    /// Corps du lot à envoyer ; `nil` s'il n'y a rien. L'ordre est celui de la saisie.
    public func corps(appelId: String, valider: Bool = false, confirmeNonPointes: Bool = false) -> LotAppelBody? {
        let l = enAttente(appelId)
        if l.isEmpty { return nil }
        return LotAppelBody(operations: l, valider: valider ? ValiderLotBody(confirmeNonPointes: confirmeNonPointes) : nil)
    }

    /// Retire du journal les opérations dont le serveur a rendu un résultat (tous les résultats sont définitifs).
    public mutating func appliquerReponse(appelId: String, _ r: ReponseLotAppel) -> BilanLot {
        let resultats = r.resultats ?? []
        let recus = Set(resultats.map(\.operationId))
        ops[appelId]?.removeAll { recus.contains($0.operationId) }
        if ops[appelId]?.isEmpty == true { ops[appelId] = nil; ordre.removeAll { $0 == appelId } }
        return BilanLot(envoyees: resultats.count, conflits: resultats.filter { $0.resultat == "conflit" }.count,
                        refusees: resultats.filter { $0.resultat == "refusee" }.count, valide: r.valide ?? false)
    }

    public mutating func toutEffacer() { ops = [:]; ordre = [] }

    public func exporter() throws -> Data { try JSONEncoder().encode(ordre.map { Entree(appel: $0, operations: ops[$0] ?? []) }) }

    public mutating func importer(_ data: Data) throws {
        let l = try JSONDecoder().decode([Entree].self, from: data)
        ops = [:]; ordre = []
        for e in l where !e.operations.isEmpty { ops[e.appel] = e.operations; ordre.append(e.appel) }
    }

    private struct Entree: Codable { let appel: String; let operations: [OperationAppel] }
}

public enum AppelHorsLigne {
    public static let messageCoupure = "Le réseau a coupé pendant l'envoi : vos gestes restent sur le téléphone et repartiront sans être comptés deux fois."

    public static func libelleBilan(_ b: BilanLot) -> String {
        let base = b.envoyees == 1 ? "1 geste envoyé" : "\(b.envoyees) gestes envoyés"
        var suite: [String] = []
        if b.valide { suite.append("appel validé") }
        if b.conflits > 0 { suite.append("\(b.conflits) à trancher par la vie scolaire") }
        if b.refusees > 0 { suite.append("\(b.refusees) refusé\(b.refusees > 1 ? "s" : "")") }
        return suite.isEmpty ? base + "." : base + " : " + suite.joined(separator: ", ") + "."
    }

    public static func libelleEnAttente(_ n: Int) -> String {
        switch n {
        case 0: return "Rien en attente."
        case 1: return "1 geste enregistré sur le téléphone, non envoyé."
        default: return "\(n) gestes enregistrés sur le téléphone, non envoyés."
        }
    }
}

public extension ApiClient {
    func envoyerLotAppel(_ appelId: String, _ corps: LotAppelBody) async throws -> ReponseLotAppel {
        try decoder(try await envoyer("POST", "/assiduite/appels/\(seg(appelId))/lot-hors-ligne", corps: try Self.encodeur.encode(corps), cle: nil))
    }
}
