import Foundation

// MARK: Accueil (socle 14, lot AC6) : main courante
// Miroir de `MainCourante.kt`. L'heure d'un fait saisi sur mobile est celle du serveur ; correction, suite, historique
// et réglages restent sur le web (D-003). Aucune copie sur l'appareil.

public struct TraceMainCourante: Codable, Equatable, Sendable {
    public let categorie: String?
    public let survenuLe: String
    public let texte: String?
    public let saisiLe: String
}

public struct FaitMainCourante: Codable, Identifiable, Equatable, Sendable {
    public let id: String
    public let categorie: String
    public let survenuLe: String
    public let texte: String?
    public let personnes: [String]?
    public let transmisA: String?
    public let saisiLe: String
    public let corrigeable: Bool?
    public let versions: [TraceMainCourante]?
    public let suites: [TraceMainCourante]?
}

/// `GET /accueil/main-courante`.
public struct MainCouranteJour: Codable, Sendable {
    public let produiteLe: String
    public let categories: [String]?
    public let entrees: [FaitMainCourante]?
}

/// Corps de `POST /accueil/main-courante`.
public struct FaitMainCouranteBody: Codable, Equatable, Sendable {
    public let categorie: String
    public let texte: String
    public let personnes: [String]
    public let transmisA: String?
}

public extension Module {
    static let mainCourante = Module(id: "mainCourante", titre: "Main courante", ordre: 139, symbole: "book")
}

public enum MainCourante {
    public static let declaration = DeclarationModule(.mainCourante, priorite: 12) { c in
        c.profil == .personnel && c.aEtablissement("accueil.main_courante")
    }

    public static let texteMax = 500
    public static let personnes = ["eleve", "parent", "personnel", "visiteur", "prestataire", "secours", "police", "inconnu"]
    public static let destinataires = ["", "direction", "cpe"]

    public static func net(_ s: String) -> String {
        s.components(separatedBy: CharacterSet.whitespacesAndNewlines.union(.controlCharacters))
            .filter { !$0.isEmpty }
            .joined(separator: " ")
    }

    public static func erreurTexte(_ texte: String) -> String? {
        let t = net(texte)
        if t.isEmpty { return "Décrivez le fait." }
        if t.unicodeScalars.count > texteMax { return "\(texteMax) caractères au plus." }
        return nil
    }

    public static func corps(_ categorie: String, _ texte: String, _ choisies: Set<String>, _ destinataire: String) -> FaitMainCouranteBody {
        FaitMainCouranteBody(
            categorie: categorie,
            texte: net(texte),
            personnes: personnes.filter { choisies.contains($0) },
            transmisA: destinataire.isEmpty ? nil : destinataire
        )
    }

    public static func intention(_ c: FaitMainCouranteBody) -> String {
        "main-courante:\(c.categorie)\u{1F}\(c.texte)\u{1F}\(c.personnes.joined(separator: ","))\u{1F}\(c.transmisA ?? "")"
    }

    public static func libelleCategorie(_ c: String) -> String {
        switch c {
        case "incident": return "Incident"
        case "incivilite": return "Incivilité"
        case "intrusion": return "Intrusion ou tentative"
        case "objet": return "Objet trouvé ou suspect"
        case "technique": return "Panne, clé, matériel"
        case "securite": return "Alarme, sécurité"
        case "famille": return "Appel ou passage d'une famille"
        case "secours": return "Secours ou forces de l'ordre"
        case "mouvement_eleve": return "Entrée ou sortie d'un élève"
        case "autre": return "Autre"
        default: return c
        }
    }

    public static func libellePersonne(_ p: String) -> String {
        switch p {
        case "eleve": return "Élève"
        case "parent": return "Parent"
        case "personnel": return "Personnel"
        case "visiteur": return "Visiteur"
        case "prestataire": return "Prestataire"
        case "secours": return "Secours"
        case "police": return "Police ou gendarmerie"
        case "inconnu": return "Personne inconnue"
        default: return p
        }
    }

    public static func libelleDestinataire(_ d: String) -> String {
        switch d {
        case "": return "Personne"
        case "direction": return "La direction"
        case "cpe": return "La vie scolaire (CPE)"
        default: return d
        }
    }

    /// Deuxième ligne : personnes par rôle, destinataire, suites.
    public static func detail(_ f: FaitMainCourante) -> String {
        var parts: [String] = []
        if let p = f.personnes, !p.isEmpty { parts.append(p.map(libellePersonne).joined(separator: ", ")) }
        if let d = f.transmisA { parts.append("à suivre : \(libelleDestinataire(d))") }
        if !(f.versions ?? []).isEmpty { parts.append("corrigé") }
        if !(f.suites ?? []).isEmpty { parts.append("suite donnée") }
        return parts.joined(separator: " · ")
    }
}

public extension ApiClient {
    func mainCourante() async throws -> MainCouranteJour { try await get("/accueil/main-courante") }

    func noterMainCourante(_ corps: FaitMainCouranteBody, cle: String? = nil) async throws -> FaitMainCourante {
        try decoder(try await envoyer("POST", "/accueil/main-courante", corps: try Self.encodeur.encode(corps), cle: cle))
    }
}
