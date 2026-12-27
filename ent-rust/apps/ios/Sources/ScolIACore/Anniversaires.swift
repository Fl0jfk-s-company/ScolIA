import Foundation

// Anniversaires du jour sur l'accueil du personnel, miroir de `Anniversaires.kt`. Ni année ni âge ; le serveur filtre.

public struct FeteEleve: Decodable, Equatable, Sendable {
    public let prenom: String
    public let nom: String
    public let classe: String

    public init(prenom: String, nom: String, classe: String) {
        self.prenom = prenom
        self.nom = nom
        self.classe = classe
    }
}

public struct FetePersonnel: Decodable, Equatable, Sendable {
    public let prenom: String
    public let nom: String
    public let fonction: String?

    public init(prenom: String, nom: String, fonction: String? = nil) {
        self.prenom = prenom
        self.nom = nom
        self.fonction = fonction
    }
}

public struct FetesJour: Decodable, Equatable, Sendable {
    public let date: String
    public let eleves: [FeteEleve]
    public let personnels: [FetePersonnel]

    public init(date: String, eleves: [FeteEleve] = [], personnels: [FetePersonnel] = []) {
        self.date = date
        self.eleves = eleves
        self.personnels = personnels
    }
}

public struct SemaineAnniversaires: Decodable, Equatable, Sendable {
    public let jours: [FetesJour]

    public init(jours: [FetesJour]) {
        self.jours = jours
    }
}

public enum Anniversaires {
    public static let chemin = "/anniversaires?jours=1"

    /// La ligne de l'accueil ; rien à fêter : pas de ligne.
    public static func ligne(_ a: SemaineAnniversaires) -> String? {
        let noms = a.jours.flatMap { j in
            j.eleves.map { "\($0.prenom) \($0.nom) (\($0.classe))" }
                + j.personnels.map { "\($0.prenom) \($0.nom)".trimmingCharacters(in: .whitespaces) }
        }
        if noms.isEmpty { return nil }
        return "Anniversaires du jour : " + noms.joined(separator: ", ")
    }
}

public extension ApiClient {
    func anniversairesDuJour() async throws -> SemaineAnniversaires {
        try await get(Anniversaires.chemin)
    }

    /// Un refus du serveur (compte sans annuaire) ne montre rien, sans message d'erreur.
    func ligneAnniversaires() async throws -> String {
        do {
            return Anniversaires.ligne(try await anniversairesDuJour()) ?? ""
        } catch ErreurApi.interdit {
            return ""
        }
    }
}
