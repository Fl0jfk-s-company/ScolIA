import Foundation

// MARK: Accueil (socle 14, lot AC8) : l'appel d'un parent devient une déclaration d'absence
// Miroir de `AppelParent.kt`. Mécanisme existant du lot 131 (`POST /vs/declarations/accueil`) : aucun second modèle
// d'absence. Le serveur décide de tout (droit `absences.declarer`, motif, période, doublon, rapprochement avec l'appel).

public struct MotifAccueil: Codable, Equatable, Hashable, Sendable {
    public let code: String
    public let libelle: String
    public init(code: String, libelle: String) { self.code = code; self.libelle = libelle }
}

/// Ce que l'accueil sait de l'élève à l'instant, sans motif (lecture journalisée par le serveur).
public struct SituationAccueilEleve: Codable, Equatable, Sendable {
    public let enSortie: Bool?
    public let prevenu: Bool?
    public let absentCeMatin: Bool?
    public let accesInterdit: Bool?
    public init(enSortie: Bool = false, prevenu: Bool = false, absentCeMatin: Bool = false, accesInterdit: Bool = false) {
        self.enSortie = enSortie; self.prevenu = prevenu; self.absentCeMatin = absentCeMatin; self.accesInterdit = accesInterdit
    }
}

public struct DeclarationAccueilBody: Codable, Equatable, Sendable {
    public let eleveId: String
    public let debutJour: String
    public let debutHeure: String?
    public let finJour: String
    public let finHeure: String?
    public let motif: String
    public let commentaire: String?
    public let declarantNom: String
    public let declarantQualite: String?
}

public struct DeclarationEnregistree: Codable, Equatable, Sendable {
    public let id: String
}

public extension Module {
    static let appelParent = Module(id: "appelParent", titre: "Appel d'un parent", ordre: 92, symbole: "phone")
}

public enum AppelParent {
    public static let action = "absences.declarer"
    public static let commentaireMax = 1000

    public static let declaration = DeclarationModule(.appelParent, priorite: 13) { c in
        c.profil == .personnel && c.aEtablissement(action)
    }

    public static let messageCoupure = "La connexion a échoué : l'absence n'est peut-être pas enregistrée. Renvoyez-la sans rien modifier (elle ne sera pas enregistrée deux fois)."

    /// Le motif système « appel » n'est jamais proposé.
    public static func motifsProposes(_ l: [MotifAccueil]) -> [MotifAccueil] { l.filter { $0.code != "appel" } }

    private static func nettoye(_ t: String) -> String { t.trimmingCharacters(in: .whitespacesAndNewlines) }
    private static func forme(_ t: String, _ motif: String) -> Bool { t.range(of: motif, options: .regularExpression) != nil }
    private static let jour = #"^\d{4}-\d{2}-\d{2}$"#
    private static let heure = #"^([01]\d|2[0-3]):[0-5]\d$"#

    /// Message d'erreur de la saisie ; `nil` si elle peut partir. Dates `AAAA-MM-JJ`, heures `HH:MM`.
    public static func erreur(debutJour: String, finJour: String, debutHeure: String, finHeure: String, motif: String, nom: String, commentaire: String) -> String? {
        let d = nettoye(debutJour)
        let f = nettoye(finJour).isEmpty ? d : nettoye(finJour)
        let dh = nettoye(debutHeure), fh = nettoye(finHeure)
        if nettoye(nom).isEmpty { return "Indiquez le nom de la personne qui a prévenu." }
        if motif.isEmpty { return "Choisissez un motif." }
        if !forme(d, jour) || !forme(f, jour) { return "Date invalide (AAAA-MM-JJ)." }
        if f < d { return "Le dernier jour ne peut pas précéder le premier." }
        if (!dh.isEmpty && !forme(dh, heure)) || (!fh.isEmpty && !forme(fh, heure)) { return "Heure invalide (HH:MM)." }
        if f == d && !dh.isEmpty && !fh.isEmpty && fh <= dh { return "L'heure de fin doit suivre l'heure de début." }
        if commentaire.count > commentaireMax { return "Le commentaire est limité à \(commentaireMax) caractères." }
        return nil
    }

    public static func corps(eleveId: String, debutJour: String, finJour: String, debutHeure: String, finHeure: String, motif: String, nom: String, qualite: String, commentaire: String) -> DeclarationAccueilBody? {
        guard erreur(debutJour: debutJour, finJour: finJour, debutHeure: debutHeure, finHeure: finHeure, motif: motif, nom: nom, commentaire: commentaire) == nil else { return nil }
        func optionnel(_ t: String) -> String? { nettoye(t).isEmpty ? nil : nettoye(t) }
        let d = nettoye(debutJour)
        return DeclarationAccueilBody(
            eleveId: eleveId, debutJour: d, debutHeure: optionnel(debutHeure).map { "\($0):00" },
            finJour: optionnel(finJour) ?? d, finHeure: optionnel(finHeure).map { "\($0):00" },
            motif: motif, commentaire: optionnel(commentaire), declarantNom: nettoye(nom), declarantQualite: optionnel(qualite))
    }

    public static func intention(_ b: DeclarationAccueilBody) -> String {
        "appel-parent:\(b.eleveId):\(b.debutJour):\(b.debutHeure ?? ""):\(b.finJour):\(b.finHeure ?? ""):\(b.motif)"
    }

    /// États lisibles, sans motif.
    public static func etats(_ s: SituationAccueilEleve) -> [String] {
        var v: [String] = []
        if s.accesInterdit ?? false { v.append("Accès à l'établissement interdit aujourd'hui") }
        if s.enSortie ?? false { v.append("En sortie : il est attendu ailleurs aujourd'hui") }
        if s.prevenu ?? false { v.append("Déjà prévenu : une absence ou un retard a été annoncé") }
        if s.absentCeMatin ?? false { v.append("Absent ce matin à l'appel") }
        return v
    }
}

public extension ApiClient {
    func motifsAccueil() async throws -> [MotifAccueil] { try await get("/motifs-absence") }

    func situationAccueil(_ eleveId: String) async throws -> SituationAccueilEleve {
        try await get("/assiduite/eleves/\(seg(eleveId))/situation-accueil")
    }

    func declarerAbsenceAccueil(_ corps: DeclarationAccueilBody, cle: String? = nil) async throws -> DeclarationEnregistree {
        try decoder(try await envoyer("POST", "/vs/declarations/accueil", corps: try Self.encodeur.encode(corps), cle: cle))
    }

    func motifsFamille() async throws -> [MotifAccueil] {
        DeclarationFamille.motifsProposes(try await get("/motifs-absence"))
    }

    func declarerAbsenceFamille(_ corps: DeclarationFamilleBody, cle: String? = nil) async throws -> DeclarationEnregistree {
        try decoder(try await envoyer("POST", "/vs/declarations/famille", corps: try Self.encodeur.encode(corps), cle: cle))
    }
}
