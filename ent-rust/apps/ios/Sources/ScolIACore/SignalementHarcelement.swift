import Foundation

// « Signaler un harcèlement » (socle 13, D9). Miroir de `SignalementHarcelement.kt`. L'accusé de réception ne dit rien de la
// suite : le serveur ne la montre pas au signalant. Jamais de cache ni d'envoi différé.

public extension Module {
    static let signalementHarcelement = Module(id: "signaler_harcelement", titre: "Signaler un harcèlement", ordre: 233, symbole: "exclamationmark.triangle")
}

/// Corps de `POST /discipline/signalements`.
public struct SaisieSignalement: Encodable, Equatable, Sendable {
    public let nature: String
    public let cadre: String
    public let recit: String
    public let eleveId: String?
    public let anonyme: Bool
    public let temoin: Bool
    public init(nature: String, cadre: String, recit: String, eleveId: String? = nil, anonyme: Bool = false, temoin: Bool = false) {
        self.nature = nature; self.cadre = cadre; self.recit = recit; self.eleveId = eleveId; self.anonyme = anonyme; self.temoin = temoin
    }
    enum CodingKeys: String, CodingKey { case nature, cadre, recit, eleveId = "eleve_id", anonyme, temoin }
}

public struct AccuseSignalement: Decodable, Equatable, Sendable {
    public let numero: String
    public let recuLe: String
    public let texte: String
}

public struct MonSignalementHarcelement: Decodable, Equatable, Identifiable, Sendable {
    public let numero: String
    public let nature: String
    public let recuLe: String
    public var id: String { numero }
}

public extension ApiClient {
    func signalerHarcelement(_ corps: SaisieSignalement, cle: String? = nil) async throws -> AccuseSignalement {
        try decoder(try await envoyer("POST", "/discipline/signalements", corps: try Self.encodeur.encode(corps), cle: cle))
    }

    func mesSignalementsHarcelement() async throws -> [MonSignalementHarcelement] {
        try await get("/discipline/signalements/miens")
    }
}

public enum SignalementHarcelement {
    public static let declaration = DeclarationModule(.signalementHarcelement) { c in
        c.profil == .personnel || c.profil == .eleve || c.profil == .famille
    }

    public static let natures: [(String, String)] = [
        ("harcelement", "Harcèlement"),
        ("cyberharcelement", "Cyberharcèlement"),
        ("violence_sexiste_sexuelle", "Violence sexiste ou sexuelle"),
        ("menace", "Menace"),
        ("intimidation", "Intimidation"),
        ("sexisme", "Agissement sexiste"),
        ("autre", "Autre atteinte"),
    ]
    public static let cadres: [(String, String)] = [
        ("etablissement", "Dans l'établissement"),
        ("internat", "À l'internat"),
        ("voyage_nuitee", "Pendant un voyage avec nuitée"),
        ("en_ligne", "En ligne"),
        ("trajet", "Sur le trajet"),
        ("autre", "Ailleurs"),
    ]

    public static let urgence = "En cas de danger immédiat, appelez le 17 ou le 112. Pour le harcèlement entre élèves, le 3018 est gratuit et confidentiel."
    public static let messageCoupure = "Le signalement n'est peut-être pas parti. Réessayez : il ne sera pas envoyé deux fois."
    private static let recitMax = 4000

    public static func erreur(nature: String?, cadre: String?, recit: String) -> String? {
        if nature == nil { return "Choisissez de quoi il s'agit." }
        if cadre == nil { return "Indiquez où cela se passe." }
        let n = recit.trimmingCharacters(in: .whitespacesAndNewlines).unicodeScalars.count
        if n == 0 { return "Racontez les faits." }
        if n > recitMax { return "Récit : \(recitMax) caractères au plus." }
        return nil
    }

    public static func intention(_ c: SaisieSignalement) -> String {
        "harcelement:\(c.nature):\(c.cadre):\(c.eleveId ?? "null"):\(c.anonyme):\(c.temoin):\(c.recit)"
    }

    public static func libelleNature(_ code: String) -> String { natures.first { $0.0 == code }?.1 ?? code }
}
