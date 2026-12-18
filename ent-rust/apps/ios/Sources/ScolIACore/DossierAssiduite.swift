import Foundation

// MARK: Dossier d'assiduité vu par la famille (socle 12, lot AS9b)
// Miroir de `DossierAssiduite.kt`. Sources : `ent-db/src/assiduite_as9.rs` (`DossierFamilleVue`, `EvenementFamilleVue`), route
// `GET /moi/eleves/{eleve_id}/dossier-assiduite`. Lecture seule : le serveur ne renvoie que les lignes que la vie scolaire a
// ouvertes à la famille (jamais une note interne, jamais l'auteur) et refuse (403) un compte sans lien avec l'élève.
// Tout le reste (saisie, annulation, clôture, signalements) reste sur le web (D-003).

public struct EvenementDossierFamille: Codable, Equatable, Sendable {
    public let type: String?
    public let typeLibelle: String?
    public let libelle: String?
    public let echeance: String?
    public let jour: String?

    public init(type: String? = "", typeLibelle: String? = "", libelle: String? = "", echeance: String? = nil, jour: String? = "") {
        self.type = type; self.typeLibelle = typeLibelle; self.libelle = libelle; self.echeance = echeance; self.jour = jour
    }
}

public struct DossierAssiduiteFamille: Codable, Equatable, Sendable {
    public let eleveId: String
    public let elevePrenom: String?
    public let eleveNom: String?
    public let anneeScolaire: String?
    public let evenements: [EvenementDossierFamille]?

    public init(eleveId: String, elevePrenom: String? = "", eleveNom: String? = "", anneeScolaire: String? = "", evenements: [EvenementDossierFamille]? = []) {
        self.eleveId = eleveId; self.elevePrenom = elevePrenom; self.eleveNom = eleveNom
        self.anneeScolaire = anneeScolaire; self.evenements = evenements
    }
}

/// Logique d'écran pure (testée hors iOS).
public enum DossierAssiduite {
    public static let messageVide = "Aucun échange n'est consigné dans le dossier d'assiduité cette année."

    /// « 2026-10-05 » → « 05/10/2026 » ; une date illisible est rendue telle quelle.
    public static func date(_ iso: String) -> String {
        let p = iso.prefix(10).split(separator: "-")
        guard p.count == 3, p[0].count == 4, p[1].count == 2, p[2].count == 2,
              p.allSatisfy({ $0.allSatisfy(\.isNumber) }), iso.prefix(10).count == 10 else { return iso }
        return "\(p[2])/\(p[1])/\(p[0])"
    }

    /// Ligne de chronologie : « 05/10/2026 · Entretien : texte (échéance 20/10/2026) ».
    public static func ligne(_ e: EvenementDossierFamille) -> String {
        let base = "\(date(e.jour ?? "")) · \(e.typeLibelle ?? "") : \(e.libelle ?? "")"
        if let ech = e.echeance { return "\(base) (échéance \(date(ech)))" }
        return base
    }

    /// Plus récent d'abord ; à jour égal, l'ordre reçu est gardé.
    public static func chronologie(_ d: DossierAssiduiteFamille) -> [EvenementDossierFamille] {
        (d.evenements ?? []).enumerated()
            .sorted { a, b in
                let ja = a.element.jour ?? "", jb = b.element.jour ?? ""
                return ja == jb ? a.offset < b.offset : ja > jb
            }
            .map(\.element)
    }

    public static func titre(_ d: DossierAssiduiteFamille) -> String {
        "\(d.elevePrenom ?? "") · année \(d.anneeScolaire ?? "")".trimmingCharacters(in: .whitespaces)
    }
}

public extension ApiClient {
    func dossierAssiduiteFamille(_ eleveId: String) async throws -> DossierAssiduiteFamille {
        try await get("/moi/eleves/\(seg(eleveId))/dossier-assiduite")
    }
}
