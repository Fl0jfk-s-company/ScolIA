import Foundation

// Premier degré (socle 50) : photos de classe sous droit à l'image et mot aux familles. Le serveur décide de tout :
// qui publie, quels élèves peuvent apparaître, qui voit.

public struct ElevePhotoClasse: Codable, Sendable, Identifiable {
    public let eleveId: String
    public let prenom: String
    public let nom: String
    public let autorise: Bool
    public var id: String { eleveId }
}

public struct PhotoClasse: Codable, Sendable, Identifiable {
    public let id: String
    public let classeId: String
    public let legende: String
    public let publieeLe: String
    public let visibleFamilles: Bool
}

public struct MotClasseBilan: Codable, Sendable {
    public let ecrits: [String]
    public let nonEcrits: [String]
}

struct PhotoClasseSaisie: Encodable {
    let legende: String
    let mimeType: String
    let contenuBase64: String
    let eleves: [String]
    let attestation: Bool
}

struct MotClasseBody: Encodable {
    let eleveIds: [String]
    let type: String
    let corps: String
}

public enum EcolePhotos {
    public static let legendeMax = 200

    /// Première chose à corriger avant de publier (`nil` : prêt).
    public static func erreur(image: Bool, legende: String, attestation: Bool) -> String? {
        if !image { return "Choisissez une photo." }
        if legende.trimmingCharacters(in: .whitespacesAndNewlines).count > legendeMax { return "La légende dépasse \(legendeMax) caractères." }
        if !attestation { return "Confirmez qu'aucun autre enfant n'est reconnaissable." }
        return nil
    }

    public static func phraseBilan(_ b: MotClasseBilan) -> String {
        let n = b.ecrits.count
        let parti = n == 0 ? "Aucun mot n'a été écrit." : n == 1 ? "Le mot est écrit pour 1 élève." : "Le mot est écrit pour \(n) élèves."
        return b.nonEcrits.isEmpty ? parti : "\(parti) Il n'a pas pu l'être pour \(b.nonEcrits.count) élève(s)."
    }
}

public extension ApiClient {
    func elevesPhotoClasse(_ classeId: String) async throws -> [ElevePhotoClasse] { try await get("/ecoles/classes/\(seg(classeId))/photos/eleves") }

    func photosClasse(_ classeId: String) async throws -> [PhotoClasse] { try await get("/ecoles/classes/\(seg(classeId))/photos") }

    func publierPhotoClasse(_ classeId: String, legende: String, mimeType: String, image: Data, eleves: [String], attestation: Bool, cle: String? = nil) async throws -> PhotoClasse {
        let corps = try Self.encodeur.encode(PhotoClasseSaisie(legende: legende, mimeType: mimeType, contenuBase64: image.base64EncodedString(), eleves: eleves, attestation: attestation))
        return try decoder(try await envoyer("POST", "/ecoles/classes/\(seg(classeId))/photos", corps: corps, cle: cle))
    }

    func photosClasseFamille(_ eleveId: String) async throws -> [PhotoClasse] { try await get("/ecoles/famille/photos/\(seg(eleveId))") }

    /// Image d'une photo ; `eleveId` pour la lecture par sa famille.
    func imagePhotoClasse(_ photoId: String, eleveId: String? = nil) async throws -> Data {
        let requete = eleveId.map { "?eleve=\(q($0))" } ?? ""
        return try await envoyer("GET", "/ecoles/photos/\(seg(photoId))/contenu\(requete)", corps: nil)
    }

    func retirerPhotoClasse(_ photoId: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/ecoles/photos/\(seg(photoId))/retirer", corps: Data("{}".utf8), cle: cle)
    }

    func motAuxFamilles(_ eleveIds: [String], corps texte: String, cle: String? = nil) async throws -> MotClasseBilan {
        let corps = try Self.encodeur.encode(MotClasseBody(eleveIds: eleveIds, type: "information", corps: texte.trimmingCharacters(in: .whitespacesAndNewlines)))
        return try decoder(try await envoyer("POST", "/messages/mots/classe", corps: corps, cle: cle))
    }
}
