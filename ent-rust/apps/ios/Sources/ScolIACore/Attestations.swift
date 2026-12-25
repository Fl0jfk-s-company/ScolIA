import Foundation

// Attestations de paiement de la famille (socle 25, lot P10), miroir de `Attestations.kt`. Sources :
// `ent-types/src/paiements_attestation.rs` (`AttestationDto`, `LigneAttestationDto`), `GET /paiements/mes-attestations`.
// Le serveur ne renvoie que les attestations délivrées au nom du payeur connecté. La délivrance reste au web. Aucun IBAN.

public struct LigneAttestation: Decodable, Equatable, Identifiable, Sendable {
    public var id: Int { rang }
    public let rang: Int
    public let eleveLibelle: String?
    public let categorie: String
    public let jour: String?
    public let montantCentimes: Int64
    public init(rang: Int = 0, eleveLibelle: String? = nil, categorie: String = "", jour: String? = nil, montantCentimes: Int64 = 0) {
        self.rang = rang; self.eleveLibelle = eleveLibelle; self.categorie = categorie; self.jour = jour; self.montantCentimes = montantCentimes
    }
    enum CodingKeys: String, CodingKey { case rang, eleveLibelle, categorie, jour, montantCentimes }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        rang = try c.decodeIfPresent(Int.self, forKey: .rang) ?? 0
        eleveLibelle = try c.decodeIfPresent(String.self, forKey: .eleveLibelle)
        categorie = try c.decodeIfPresent(String.self, forKey: .categorie) ?? ""
        jour = try c.decodeIfPresent(String.self, forKey: .jour)
        montantCentimes = try c.decodeIfPresent(Int64.self, forKey: .montantCentimes) ?? 0
    }
}

public struct AttestationFamille: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let numero: String
    public let typeAttestation: String
    public let periodeDebut: String
    public let periodeFin: String
    public let totalCentimes: Int64
    public let empreinte: String
    public let delivreLe: String
    public let lignes: [LigneAttestation]
    public let conforme: Bool
    public init(id: String, numero: String, typeAttestation: String = "", periodeDebut: String = "", periodeFin: String = "",
                totalCentimes: Int64 = 0, empreinte: String = "", delivreLe: String = "", lignes: [LigneAttestation] = [], conforme: Bool = true) {
        self.id = id; self.numero = numero; self.typeAttestation = typeAttestation; self.periodeDebut = periodeDebut
        self.periodeFin = periodeFin; self.totalCentimes = totalCentimes; self.empreinte = empreinte; self.delivreLe = delivreLe
        self.lignes = lignes; self.conforme = conforme
    }
    enum CodingKeys: String, CodingKey {
        case id, numero, typeAttestation, periodeDebut, periodeFin, totalCentimes, empreinte, delivreLe, lignes, conforme
    }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        numero = try c.decode(String.self, forKey: .numero)
        typeAttestation = try c.decodeIfPresent(String.self, forKey: .typeAttestation) ?? ""
        periodeDebut = try c.decodeIfPresent(String.self, forKey: .periodeDebut) ?? ""
        periodeFin = try c.decodeIfPresent(String.self, forKey: .periodeFin) ?? ""
        totalCentimes = try c.decodeIfPresent(Int64.self, forKey: .totalCentimes) ?? 0
        empreinte = try c.decodeIfPresent(String.self, forKey: .empreinte) ?? ""
        delivreLe = try c.decodeIfPresent(String.self, forKey: .delivreLe) ?? ""
        lignes = try c.decodeIfPresent([LigneAttestation].self, forKey: .lignes) ?? []
        conforme = try c.decodeIfPresent(Bool.self, forKey: .conforme) ?? true
    }
}

public extension Module {
    /// Attestations de paiement délivrées au nom du payeur. Famille seulement.
    static let attestations = Module(id: "mes_attestations", titre: "Mes attestations", ordre: 109, symbole: "checkmark.seal")
}

public let declarationAttestations = DeclarationModule(.attestations) { $0.profil == .famille }

/// Logique d'écran pure, miroir de `object Attestations` (Kotlin). Le serveur reste la référence pour toute règle.
public enum Attestations {
    public static func libelleType(_ t: String) -> String {
        switch t {
        case "paiement": return "Attestation de paiement"
        case "frais_garde": return "Attestation de frais de garde"
        case "situation": return "Attestation de situation"
        case "releve": return "Relevé de compte"
        default: return "Attestation"
        }
    }

    public static func libelleCategorie(_ c: String) -> String {
        switch c {
        case "garderie": return "Garderie"
        case "cantine": return "Cantine"
        case "scolarite": return "Scolarité"
        default: return c.prefix(1).uppercased() + c.dropFirst().replacingOccurrences(of: "_", with: " ")
        }
    }

    public static func titre(_ a: AttestationFamille) -> String {
        "\(libelleType(a.typeAttestation)) \(a.numero) · \(Recus.euros(a.totalCentimes))"
    }

    public static func periode(_ a: AttestationFamille) -> String { "Du \(Recus.date(a.periodeDebut)) au \(Recus.date(a.periodeFin))" }

    public static func libelleLigne(_ l: LigneAttestation) -> String {
        var eleve = ""
        if let e = l.eleveLibelle, !e.trimmingCharacters(in: .whitespaces).isEmpty { eleve = "\(e) · " }
        return "\(eleve)\(libelleCategorie(l.categorie)) : \(Recus.euros(l.montantCentimes))"
    }

    /// Les plus récentes d'abord.
    public static func ordonnees(_ l: [AttestationFamille]) -> [AttestationFamille] {
        l.sorted { $0.delivreLe != $1.delivreLe ? $0.delivreLe > $1.delivreLe : $0.numero > $1.numero }
    }

    public static func alerteConformite(_ a: AttestationFamille) -> String? {
        a.conforme ? nil : "Le contenu de cette attestation ne correspond plus à son empreinte : signalez-le à l'établissement."
    }
}

public extension ApiClient {
    func mesAttestations() async throws -> [AttestationFamille] { try await get("/paiements/mes-attestations") }
}
