import Foundation

// MARK: Accueil et sûreté (socle 14, lot AC2) : remise d'un élève à une personne
// Miroir de `RemiseEleve.kt`. Sources : `ent-types/src/accueil.rs` (`PersonnesAutoriseesDto`, `PersonneRemiseDto`,
// `RemiseSaisieDto`, `RemiseDto`), `ent-db/src/accueil_ac2.rs` (R-AC9 à R-AC13). Le serveur décide de tout (droit
// `accueil.remise`, règle du socle 4, interdiction qui l'emporte, pièce d'identité vue, refus tracé sans motif). L'appli ne
// propose de remettre qu'à une personne « autorisée » aujourd'hui et n'affiche jamais le motif d'une interdiction.

public struct PersonneRemise: Codable, Equatable, Hashable, Sendable {
    public let personneId: String
    public let nom: String
    public let prenom: String
    /// Relation avec l'élève ; absente pour une personne interdite.
    public let relation: String?
    public init(personneId: String, nom: String, prenom: String, relation: String? = nil) {
        self.personneId = personneId; self.nom = nom; self.prenom = prenom; self.relation = relation
    }
}

/// `GET /accueil/eleves/{id}/personnes-autorisees` : qui peut prendre l'élève aujourd'hui (interdictions sans motif).
public struct PersonnesPourRemise: Codable, Equatable, Sendable {
    public let eleveId: String
    public let jour: String
    public let autorisees: [PersonneRemise]?
    public let interdites: [PersonneRemise]?
    /// Une interdiction sans personne identifiée est en vigueur : aucune remise.
    public let interdictionSansCible: Bool?
    public init(eleveId: String, jour: String, autorisees: [PersonneRemise] = [], interdites: [PersonneRemise] = [], interdictionSansCible: Bool = false) {
        self.eleveId = eleveId; self.jour = jour; self.autorisees = autorisees; self.interdites = interdites; self.interdictionSansCible = interdictionSansCible
    }
}

public struct RemiseEleveBody: Codable, Equatable, Sendable {
    public let eleveId: String
    public let personneId: String
    public let motif: String
    public let pieceVerifiee: Bool
    public init(eleveId: String, personneId: String, motif: String, pieceVerifiee: Bool) {
        self.eleveId = eleveId; self.personneId = personneId; self.motif = motif; self.pieceVerifiee = pieceVerifiee
    }
}

public struct RemiseEleveFaite: Codable, Equatable, Sendable {
    public let id: String
    public let eleveId: String
    public let personneId: String
    public let issue: String
    public let verdict: String
    public let relation: String?
    public let motif: String
    public let a: String
}

public extension Module {
    static let remiseEleve = Module(id: "remiseEleve", titre: "Remise d'un élève", ordre: 123, symbole: "figure.2.arms.open")
}

public enum RemiseEleve {
    public static let action = "accueil.remise"

    /// Remettre un élève : `accueil.remise`, portée établissement.
    public static let declaration = DeclarationModule(.remiseEleve, priorite: 13) { c in
        c.profil == .personnel && c.aEtablissement(action)
    }

    public static let motifs = ["fin_de_journee", "sortie_anticipee", "rendez_vous", "maladie_famille", "autre"]

    public static let messageCoupure = "La connexion a échoué : la remise n'est peut-être pas enregistrée. Renvoyez-la sans rien modifier (elle ne sera pas enregistrée deux fois) ou relisez l'élève avant de décider."
    public static let messagePiece = "Vérifiez la pièce d'identité de la personne avant la remise : ne notez jamais son numéro, indiquez seulement qu'elle a été vue."
    public static let messageSansCible = "Une interdiction est en vigueur sans personne identifiée : ne remettez pas l'élève et prévenez la direction."
    public static let messageAucune = "Aucune personne n'est autorisée à prendre cet élève aujourd'hui : ne le remettez pas et prévenez la direction."

    public static func libelleMotif(_ m: String) -> String {
        switch m {
        case "fin_de_journee": return "Fin de journée"
        case "sortie_anticipee": return "Sortie anticipée"
        case "rendez_vous": return "Rendez-vous"
        case "maladie_famille": return "Maladie dans la famille"
        case "autre": return "Autre"
        default: return m
        }
    }

    public static func nomComplet(_ p: PersonneRemise) -> String { "\(p.prenom) \(p.nom)" }
    public static func detailPersonne(_ p: PersonneRemise) -> String { p.relation ?? "" }

    /// Jamais de remise proposée si une interdiction sans cible est en vigueur, ni sans personne autorisée.
    public static func remisePossible(_ p: PersonnesPourRemise) -> Bool {
        !(p.interdictionSansCible ?? false) && !(p.autorisees ?? []).isEmpty
    }

    public static func messageBlocage(_ p: PersonnesPourRemise) -> String? {
        if p.interdictionSansCible ?? false { return messageSansCible }
        if (p.autorisees ?? []).isEmpty { return messageAucune }
        return nil
    }

    /// Un motif de la liste fermée et la pièce d'identité vue ; sinon `nil`. Le serveur revérifie tout.
    public static func corps(eleveId: String, personneId: String?, motif: String, pieceVue: Bool) -> RemiseEleveBody? {
        guard let personneId, motifs.contains(motif), pieceVue else { return nil }
        return RemiseEleveBody(eleveId: eleveId, personneId: personneId, motif: motif, pieceVerifiee: true)
    }

    public static func intention(_ b: RemiseEleveBody) -> String { "remise:\(b.eleveId):\(b.personneId):\(b.motif)" }

    public static func questionRemise(_ eleve: String, _ personne: PersonneRemise, _ motif: String) -> String {
        "Remettre \(eleve) à \(nomComplet(personne)) ? (\(libelleMotif(motif).lowercased()))"
    }

    public static func infoRemise(_ eleve: String, _ personne: PersonneRemise, _ motif: String) -> String {
        "\(eleve) remis à \(nomComplet(personne))." + (motif != "fin_de_journee" ? " La sortie anticipée est connue de l'appel du jour et les responsables sont prévenus." : "")
    }
}

public extension ApiClient {
    func personnesPourRemise(_ eleveId: String) async throws -> PersonnesPourRemise {
        try await get("/accueil/eleves/\(seg(eleveId))/personnes-autorisees")
    }

    /// 201. Un refus du serveur (personne interdite ou non autorisée) revient en erreur 403 avec un message sans motif.
    func remettreEleve(_ corps: RemiseEleveBody, cle: String? = nil) async throws -> RemiseEleveFaite {
        try decoder(try await envoyer("POST", "/accueil/remises", corps: try Self.encodeur.encode(corps), cle: cle))
    }
}
