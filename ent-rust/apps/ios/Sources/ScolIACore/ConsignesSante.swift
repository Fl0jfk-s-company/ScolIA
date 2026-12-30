import Foundation

// Consignes de santé du jour (socle 34, S2c, SAN-202), miroir de `ConsignesSante.kt` (Android) : quoi faire pour chaque élève,
// jamais pourquoi. Même route que le web ; le serveur décide qui lit quelle liste, compte sans les nommer les fiches protégées
// et trace chaque lecture. Rien n'est gardé hors ligne (`/sante/`).

/// Une consigne en vigueur : seul son libellé est un texte publié.
public struct ConsigneDuJour: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let libelle: String
    public let du: String
    public let au: String?
}

/// La trousse telle qu'un adulte la voit : lieu et état, sans mot médical.
public struct TrousseDuJour: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let lieu: String
    public let porteeParEleve: Bool?
    public let etat: String?
}

public struct EleveAConsignes: Decodable, Equatable, Identifiable, Sendable {
    public var id: String { eleveId }
    public let eleveId: String
    public let nom: String
    public let prenom: String
    public let classe: String?
    public let consignes: [ConsigneDuJour]?
    public let trousses: [TrousseDuJour]?
}

public struct ConsignesDuJour: Decodable, Equatable, Sendable {
    public let audience: String
    public let jour: String
    public let eleves: [EleveAConsignes]?
    /// Élèves à fiche protégée, comptés seulement.
    public let masques: Int?
}

public struct AudienceConsignes: Equatable, Identifiable, Sendable {
    public var id: String { code }
    public let code: String
    public let libelle: String
}

public extension Module {
    static let consignesSante = Module(id: "consignesSante", titre: "Consignes de santé", ordre: 221, symbole: "cross.case")
}

public extension ApiClient {
    func consignesDuJour(_ audience: String) async throws -> ConsignesDuJour {
        try await get("/sante/consignes/du-jour?audience=\(seg(audience))")
    }
}

public enum ConsignesSante {
    private static let toutes: [(code: String, libelle: String, droits: [String])] = [
        ("professeurs", "Mes élèves", ["contraintes.lire"]),
        ("restauration", "Restauration", ["repas.gerer", "repas.scanner"]),
        ("sorties", "Sorties", ["sorties.gerer", "sorties.controler"]),
        ("internat_nuit", "Internat de nuit", ["internat.lire", "internat.appel"]),
    ]

    /// Le personnel qui encadre des élèves (enseignement, repas, sorties, internat, aménagements) ; le serveur juge.
    public static let declaration = DeclarationModule(.consignesSante) { c in
        c.profil == .personnel && (c.enseigne || toutes.contains { $0.droits.contains { c.a($0) } } || c.a("amenagements.lire"))
    }

    public static let aesh = AudienceConsignes(code: "aesh", libelle: "Mes accompagnés")
    public static let aucune = "Aucune consigne en vigueur aujourd'hui."
    public static let refus = "Vous n'avez pas accès aux consignes de cette liste."

    /// Listes proposées : celles des droits, puis « Mes accompagnés » pour qui lit les aménagements.
    public static func audiences(_ droits: [Droit], enseigne: Bool) -> [AudienceConsignes] {
        let actions = Set(droits.map(\.action))
        var l = toutes.filter { a in (a.code == "professeurs" && enseigne) || a.droits.contains { actions.contains($0) } }
            .map { AudienceConsignes(code: $0.code, libelle: $0.libelle) }
        if actions.contains("amenagements.lire") || l.isEmpty { l.append(aesh) }
        return l
    }

    public static func nom(_ e: EleveAConsignes) -> String {
        [Optional("\(e.prenom) \(e.nom)"), e.classe].compactMap { $0 }.joined(separator: " · ")
    }

    public static func masques(_ n: Int) -> String? { n <= 0 ? nil : "\(n) autre(s) élève(s) : voir l'infirmerie." }

    public static func trousse(_ t: TrousseDuJour) -> String {
        let lieu = t.porteeParEleve == true ? "Trousse portée par l'élève" : "Trousse : \(t.lieu)"
        switch t.etat {
        case "manquante": return "\(lieu) (manquante)"
        case "sortie": return "\(lieu) (sortie)"
        default: return lieu
        }
    }

    public static func detail(_ e: EleveAConsignes) -> String {
        ((e.consignes ?? []).map(\.libelle) + (e.trousses ?? []).map(trousse)).joined(separator: "\n")
    }
}
