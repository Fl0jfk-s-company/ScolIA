import Foundation

// CDI : récolement au scanner (socle 45, BIB9), miroir de `CdiRecolement.kt`. Droit `cdi.exemplaires`. Le mobile scanne et
// lit le bilan ; ouvrir et clore une campagne restent sur le web. Rien n'est gardé hors ligne (préfixe `/cdi/`).

public struct RecolementCdi: Decodable, Equatable, Identifiable, Hashable, Sendable {
    public let id: String
    public let libelle: String
    public let ouvertLe: String
    public let closLe: String?
    public let scannes: Int64
}

public struct LigneRecolementCdi: Decodable, Equatable, Sendable {
    public let exemplaireId: String
    public let codeBarres: String
    public let titre: String
}

public struct BilanRecolementCdi: Decodable, Equatable, Sendable {
    public let attendus: Int64
    public let scannes: Int64
    public let manquantsTotal: Int64
    public let manquants: [LigneRecolementCdi]
    public let enPretMaisPresents: [LigneRecolementCdi]
    public let malRanges: [LigneRecolementCdi]
    public let inconnus: [String]
}

struct ScanRecolementBody: Encodable { let codeBarres: String }

public extension Module {
    static let cdiRecolement = Module(id: "cdiRecolement", titre: "Inventaire du CDI", ordre: 261, symbole: "barcode.viewfinder")
}

/// Logique d'écran pure (testée hors iOS).
public enum RecolementCdiRegles {
    public static let declaration = DeclarationModule(.cdiRecolement) { c in c.profil == .personnel && c.a("cdi.exemplaires") }

    public static func ouvertes(_ l: [RecolementCdi]) -> [RecolementCdi] { l.filter { $0.closLe == nil } }

    /// Code-barres d'exemplaire accepté par le serveur (40 caractères au plus), sinon `nil`.
    public static func code(_ lu: String) -> String? {
        let t = lu.trimmingCharacters(in: .whitespacesAndNewlines)
        let interdit = t.contains { ch in
            ch.isWhitespace || ch.unicodeScalars.contains { s in s.properties.generalCategory == .control }
        }
        return t.isEmpty || t.unicodeScalars.count > 40 || interdit ? nil : t
    }

    public static func resume(_ b: BilanRecolementCdi) -> String {
        "\(b.scannes) scannés · \(b.attendus) attendus · \(b.manquantsTotal) manquants"
    }

    public static func libelleLigne(_ l: LigneRecolementCdi) -> String { l.titre.isEmpty ? "Document" : l.titre }

    public static func intentionScan(_ campagneId: String, _ code: String) -> String { "cdi-recolement:\(campagneId):\(code)" }
}

public extension ApiClient {
    func recolementsCdi() async throws -> [RecolementCdi] { try await get("/cdi/recolements") }

    func scannerRecolementCdi(_ campagneId: String, _ code: String, cle: String? = nil) async throws -> RecolementCdi {
        try decoder(try await envoyer("POST", "/cdi/recolements/\(seg(campagneId))/scans",
                                      corps: try Self.encodeur.encode(ScanRecolementBody(codeBarres: code)), cle: cle))
    }

    func bilanRecolementCdi(_ campagneId: String) async throws -> BilanRecolementCdi {
        try await get("/cdi/recolements/\(seg(campagneId))/bilan")
    }
}
