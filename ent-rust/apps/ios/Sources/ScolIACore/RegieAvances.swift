import Foundation

// Régie d'avances (socle 48, CG4b) : le régisseur désigné saisit ses dépenses et photographie les justificatifs. Miroir de `RegieAvances.kt`.
// Sources : `ent-api/src/comptabilite_regie.rs`. Création de la régie, avance, validation des dépenses et clôture restent sur le web (D-003).
// Le serveur juge tout : plafonds, délai, droits. Décodé avec `.convertFromSnakeCase`, encodé en snake_case. Montants en centimes.

/// `GET /comptabilite/regies` : la régie du régisseur, avec ses soldes.
public struct RegieMobile: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let code: String
    public let libelle: String
    /// `active` ou `close`.
    public let etat: String
    public let plafondDepenseCentimes: Int64
    public let delaiJustificatifHeures: Int
    public let especesAttenduesCentimes: Int64
    public let disponibleDepenseCentimes: Int64
    public let nbAJustifier: Int
    public let nbEnRetard: Int
    public let avanceConsentie: Bool

    enum CodingKeys: String, CodingKey {
        case id, code, libelle, etat, plafondDepenseCentimes, delaiJustificatifHeures, especesAttenduesCentimes
        case disponibleDepenseCentimes, nbAJustifier, nbEnRetard, avanceConsentie
    }

    public init(id: String, code: String, libelle: String, etat: String, plafondDepenseCentimes: Int64, delaiJustificatifHeures: Int,
                especesAttenduesCentimes: Int64, disponibleDepenseCentimes: Int64, nbAJustifier: Int = 0, nbEnRetard: Int = 0, avanceConsentie: Bool = false) {
        self.id = id; self.code = code; self.libelle = libelle; self.etat = etat
        self.plafondDepenseCentimes = plafondDepenseCentimes; self.delaiJustificatifHeures = delaiJustificatifHeures
        self.especesAttenduesCentimes = especesAttenduesCentimes; self.disponibleDepenseCentimes = disponibleDepenseCentimes
        self.nbAJustifier = nbAJustifier; self.nbEnRetard = nbEnRetard; self.avanceConsentie = avanceConsentie
    }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        code = try c.decode(String.self, forKey: .code)
        libelle = try c.decode(String.self, forKey: .libelle)
        etat = try c.decode(String.self, forKey: .etat)
        plafondDepenseCentimes = try c.decode(Int64.self, forKey: .plafondDepenseCentimes)
        delaiJustificatifHeures = try c.decode(Int.self, forKey: .delaiJustificatifHeures)
        especesAttenduesCentimes = try c.decode(Int64.self, forKey: .especesAttenduesCentimes)
        disponibleDepenseCentimes = try c.decode(Int64.self, forKey: .disponibleDepenseCentimes)
        nbAJustifier = try c.decodeIfPresent(Int.self, forKey: .nbAJustifier) ?? 0
        nbEnRetard = try c.decodeIfPresent(Int.self, forKey: .nbEnRetard) ?? 0
        avanceConsentie = try c.decodeIfPresent(Bool.self, forKey: .avanceConsentie) ?? false
    }
}

/// `GET /comptabilite/regies/depenses` : une dépense du régisseur.
public struct DepenseRegieMobile: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let regieId: String
    public let numero: String
    public let dateDepense: String
    public let montantCentimes: Int64
    public let libelle: String
    public let commercant: String?
    /// `a_justifier`, `a_valider`, `validee`, `refusee`, `regularisee` ou `annulee`.
    public let etat: String
    public let echeanceJustificatif: String
    public let aJustificatif: Bool
    public let enRetard: Bool
    public let motif: String?

    enum CodingKeys: String, CodingKey {
        case id, regieId, numero, dateDepense, montantCentimes, libelle, commercant, etat, echeanceJustificatif, aJustificatif, enRetard, motif
    }

    public init(id: String, regieId: String, numero: String, dateDepense: String, montantCentimes: Int64, libelle: String, commercant: String? = nil,
                etat: String, echeanceJustificatif: String, aJustificatif: Bool = false, enRetard: Bool = false, motif: String? = nil) {
        self.id = id; self.regieId = regieId; self.numero = numero; self.dateDepense = dateDepense; self.montantCentimes = montantCentimes
        self.libelle = libelle; self.commercant = commercant; self.etat = etat; self.echeanceJustificatif = echeanceJustificatif
        self.aJustificatif = aJustificatif; self.enRetard = enRetard; self.motif = motif
    }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        regieId = try c.decode(String.self, forKey: .regieId)
        numero = try c.decode(String.self, forKey: .numero)
        dateDepense = try c.decode(String.self, forKey: .dateDepense)
        montantCentimes = try c.decode(Int64.self, forKey: .montantCentimes)
        libelle = try c.decode(String.self, forKey: .libelle)
        commercant = try c.decodeIfPresent(String.self, forKey: .commercant)
        etat = try c.decode(String.self, forKey: .etat)
        echeanceJustificatif = try c.decode(String.self, forKey: .echeanceJustificatif)
        aJustificatif = try c.decodeIfPresent(Bool.self, forKey: .aJustificatif) ?? false
        enRetard = try c.decodeIfPresent(Bool.self, forKey: .enRetard) ?? false
        motif = try c.decodeIfPresent(String.self, forKey: .motif)
    }
}

/// Photo du justificatif : octets en base64 ; le serveur décide du type réel.
public struct FichierRegie: Encodable, Equatable, Sendable {
    public let nom: String
    public let mimeType: String
    public let contenuBase64: String
    public init(nom: String, mimeType: String, contenuBase64: String) { self.nom = nom; self.mimeType = mimeType; self.contenuBase64 = contenuBase64 }
}

/// `POST /comptabilite/regies/{id}/depenses`.
public struct SaisirDepenseRegie: Encodable, Equatable, Sendable {
    public let dateDepense: String
    public let montantCentimes: Int64
    public let libelle: String
    public let commercant: String?
    public let fichier: FichierRegie?
    public init(dateDepense: String, montantCentimes: Int64, libelle: String, commercant: String? = nil, fichier: FichierRegie? = nil) {
        self.dateDepense = dateDepense; self.montantCentimes = montantCentimes; self.libelle = libelle; self.commercant = commercant; self.fichier = fichier
    }
}

struct DeposerJustificatifRegieBody: Encodable, Sendable { let fichier: FichierRegie }

public extension Module {
    static let regieAvances = Module(id: "regieAvances", titre: "Régie d'avances", ordre: 250, symbole: "list.bullet")
}

public enum CheminsRegie {
    public static let regies = "/comptabilite/regies"
    public static func depenses(_ regie: String) -> String { "/comptabilite/regies/depenses?regie_id=\(seg(regie))" }
    public static func saisir(_ regie: String) -> String { "/comptabilite/regies/\(seg(regie))/depenses" }
    public static func justificatif(_ depense: String) -> String { "/comptabilite/regies/depenses/\(seg(depense))/justificatif" }
}

public extension ApiClient {
    func regiesAvances() async throws -> [RegieMobile] { try await get(CheminsRegie.regies) }
    func depensesRegie(_ regie: String) async throws -> [DepenseRegieMobile] { try await get(CheminsRegie.depenses(regie)) }

    /// `POST /comptabilite/regies/{id}/depenses` (201). `cle` rejouée après une coupure : aucune dépense en double.
    func saisirDepenseRegie(_ regie: String, _ corps: SaisirDepenseRegie, cle: String? = nil) async throws -> DepenseRegieMobile {
        let d = try await envoyer("POST", CheminsRegie.saisir(regie), corps: try Self.encodeur.encode(corps), cle: cle)
        return try decoder(d)
    }

    /// `POST /comptabilite/regies/depenses/{id}/justificatif`.
    func deposerJustificatifRegie(_ depense: String, _ fichier: FichierRegie, cle: String? = nil) async throws -> DepenseRegieMobile {
        let d = try await envoyer("POST", CheminsRegie.justificatif(depense), corps: try Self.encodeur.encode(DeposerJustificatifRegieBody(fichier: fichier)), cle: cle)
        return try decoder(d)
    }
}

public enum RegieAvances {
    /// Visible du seul personnel qui détient `regie.depenser` ; le serveur reste seul juge de chaque appel.
    public static let declaration = DeclarationModule(.regieAvances) { c in
        c.profil == .personnel && c.aEtablissement("regie.depenser")
    }

    /// `1250` → « 12,50 € » : arithmétique entière, jamais de flottant.
    public static func euros(_ centimes: Int64) -> String {
        let signe = centimes < 0 ? "-" : ""
        let a = centimes < 0 ? -centimes : centimes
        let c = a % 100
        return "\(signe)\(a / 100),\(c < 10 ? "0" : "")\(c) €"
    }

    /// « 12,5 », « 12.50 » ou « 12 » → centimes ; `nil` si ce n'est pas un montant positif à deux décimales au plus.
    public static func centimes(_ saisie: String) -> Int64? {
        let s = saisie.trimmingCharacters(in: .whitespaces).replacingOccurrences(of: " ", with: "")
            .replacingOccurrences(of: "€", with: "").replacingOccurrences(of: ".", with: ",")
        if s.isEmpty { return nil }
        let parts = s.split(separator: ",", maxSplits: 1, omittingEmptySubsequences: false).map(String.init)
        let e = parts[0]
        let d = parts.count > 1 ? parts[1] : ""
        func chiffres(_ x: String) -> Bool { x.allSatisfy { $0 >= "0" && $0 <= "9" } }
        if e.isEmpty || e.count > 9 || !chiffres(e) || d.count > 2 || !chiffres(d) { return nil }
        guard let ent = Int64(e), let dec = Int64(d.padding(toLength: 2, withPad: "0", startingAt: 0)) else { return nil }
        let v = ent * 100 + dec
        return v > 0 ? v : nil
    }

    public static func libelleEtat(_ etat: String) -> String {
        switch etat {
        case "a_justifier": return "Justificatif attendu"
        case "a_valider": return "À valider"
        case "validee": return "Validée"
        case "refusee": return "Refusée"
        case "regularisee": return "Régularisée"
        case "annulee": return "Annulée"
        default: return etat
        }
    }

    /// La photo se dépose tant que la dépense n'est ni validée, ni régularisée, ni annulée.
    public static func justifiable(_ d: DepenseRegieMobile) -> Bool { d.etat == "a_justifier" || d.etat == "a_valider" || d.etat == "refusee" }

    /// Contrôle de saisie avant envoi : le serveur juge aussi (plafond, espèces, date).
    public static func depenseValide(montant: String, objet: String) -> Bool {
        let o = objet.trimmingCharacters(in: .whitespacesAndNewlines)
        return centimes(montant) != nil && !o.isEmpty && o.count <= 200
    }

    public static func resume(_ r: RegieMobile) -> String {
        r.avanceConsentie
            ? "Espèces attendues \(euros(r.especesAttenduesCentimes)) ; dépense possible jusqu'à \(euros(r.disponibleDepenseCentimes))."
            : "Avance non consentie : voir la comptabilité."
    }

    /// Alerte en mots : jamais la seule couleur.
    public static func alerte(_ r: RegieMobile) -> String? {
        r.nbEnRetard > 0 ? "\(r.nbEnRetard) justificatif(s) en retard : aucune nouvelle dépense tant qu'ils manquent (délai de \(r.delaiJustificatifHeures) h)." : nil
    }

    public static func detail(_ d: DepenseRegieMobile) -> String {
        [d.commercant.flatMap { $0.trimmingCharacters(in: .whitespaces).isEmpty ? nil : $0 },
         d.enRetard ? "justificatif en retard" : nil,
         d.motif.flatMap { $0.trimmingCharacters(in: .whitespaces).isEmpty ? nil : $0}]
            .compactMap { $0 }.joined(separator: " — ")
    }
}
