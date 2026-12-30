import Foundation

// MARK: Sortie exceptionnelle (socle 14, AS3) : la famille demande, la vie scolaire décide. Miroir de `SortieDemande.kt`.

public struct DemandeSortie: Codable, Equatable, Identifiable, Sendable {
    public let id: String
    public let eleveId: String
    public let jour: String
    public let creneau: String
    public let motif: String
    public let statut: String
    public let decisionNote: String?
}

public struct DemandeSortieBody: Codable, Equatable, Sendable {
    public let jour: String
    public let creneau: String
    public let motif: String
}

public extension Module {
    static let sortieDemande = Module(id: "sortieDemande", titre: "Sortie exceptionnelle", ordre: 93, symbole: "figure.walk")
}

public enum SortieDemande {
    public static let declaration = DeclarationModule(.sortieDemande) { $0.profil == .famille }

    public static let creneaux = ["matin", "midi", "soir"]

    public static func libelleCreneau(_ c: String) -> String {
        c == "matin" ? "Matin" : (c == "midi" ? "Midi" : "Soir")
    }

    public static func libelleStatut(_ s: String) -> String {
        s == "acceptee" ? "Acceptée" : (s == "refusee" ? "Refusée" : "En attente de réponse")
    }

    public static func corps(jour: String, creneau: String, motif: String) -> DemandeSortieBody? {
        let j = jour.trimmingCharacters(in: .whitespaces)
        let m = motif.trimmingCharacters(in: .whitespacesAndNewlines)
        guard j.range(of: "^\\d{4}-\\d{2}-\\d{2}$", options: .regularExpression) != nil,
              creneaux.contains(creneau), !m.isEmpty, m.count <= 500 else { return nil }
        return DemandeSortieBody(jour: j, creneau: creneau, motif: m)
    }

    public static func intention(_ eleveId: String, _ b: DemandeSortieBody) -> String { "sortie:\(eleveId):\(b.jour):\(b.creneau):\(b.motif)" }
}

public extension ApiClient {
    func demandesSortie(_ eleveId: String) async throws -> [DemandeSortie] {
        try await get("/eleves/\(seg(eleveId))/sorties/demandes")
    }

    func demanderSortie(_ eleveId: String, _ corps: DemandeSortieBody, cle: String? = nil) async throws -> DemandeSortie {
        try decoder(try await envoyer("POST", "/eleves/\(seg(eleveId))/sorties/demandes", corps: try Self.encodeur.encode(corps), cle: cle))
    }
}

// MARK: Options de sortie (AS2) et contrôle par la carte (AS5)

public struct ChoixSortie: Codable, Equatable, Sendable {
    public let saisi: Bool
    public let matin: Bool
    public let midi: Bool
    public let soir: Bool
    public let permisMatin: Bool
    public let permisMidi: Bool
    public let permisSoir: Bool
    public let interdit: Bool
    public let modifiable: Bool
}

public struct ChoixSortieBody: Codable, Equatable, Sendable {
    public let matin: Bool
    public let midi: Bool
    public let soir: Bool
    public init(matin: Bool, midi: Bool, soir: Bool) { self.matin = matin; self.midi = midi; self.soir = soir }
}

public struct PassageCarteBody: Codable, Equatable, Sendable {
    public let numero: String
    public let creneau: String
    public init(numero: String, creneau: String) { self.numero = numero; self.creneau = creneau }
}

public struct VerdictPortail: Codable, Equatable, Sendable {
    public let verdict: String
    public let motif: String?
    public let eleveLabel: String?
}

public extension Module {
    static let controleSortie = Module(id: "controleSortie", titre: "Contrôle au portail", ordre: 222, symbole: "person.badge.shield.checkmark")
}

public enum ControleSortie {
    public static let action = "sorties.controler"
    public static let declaration = DeclarationModule(.controleSortie) { c in c.profil == .personnel && c.aEtablissement(action) }

    public static func titre(_ v: VerdictPortail) -> String {
        "\(v.eleveLabel ?? "Élève") : \(v.verdict == "autorisee" ? "sortie autorisée" : "sortie refusée")"
    }
}

public extension ApiClient {
    func choixSortie(_ eleveId: String) async throws -> ChoixSortie { try await get("/eleves/\(seg(eleveId))/sorties/choix") }

    func enregistrerChoixSortie(_ eleveId: String, _ corps: ChoixSortieBody) async throws {
        _ = try await envoyer("PUT", "/eleves/\(seg(eleveId))/sorties", corps: try Self.encodeur.encode(corps))
    }

    func annulerDemandeSortie(_ eleveId: String, _ demandeId: String) async throws {
        _ = try await envoyer("POST", "/eleves/\(seg(eleveId))/sorties/demandes/\(seg(demandeId))/annuler", corps: Data("{}".utf8))
    }

    func controlerCarte(_ corps: PassageCarteBody, cle: String? = nil) async throws -> VerdictPortail {
        try decoder(try await envoyer("POST", "/vs/sorties/controle-carte", corps: try Self.encodeur.encode(corps), cle: cle))
    }
}
