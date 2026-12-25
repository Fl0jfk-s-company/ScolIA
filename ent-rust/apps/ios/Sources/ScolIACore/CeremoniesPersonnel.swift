import Foundation

// Cérémonies de remise des diplômes, côté personnel (socle 38, lot EX15 mobile ; EXA-440 à 452), miroir de
// `CeremoniesPersonnel.kt`. Sources : `ent-db/src/examens_ex15.rs` (`CeremonieVue`, `ListeImprimable`, `ReponsesCeremonie`) et
// `ent-api/src/examens_ex15.rs`. Le secrétariat crée la cérémonie, suit les réponses en nombres, lit la liste des élèves qui
// peuvent y figurer, envoie les convocations, la marque tenue ou l'annule. Le serveur juge tout (droit `examens.session_gerer`) :
// la liste n'inclut jamais un élève opposé (R-EX29) ni un mineur sans accord, et ne dit pas pourquoi. L'invitation des élèves, les
// accords et les oppositions restent sur le web. Rien n'est gardé hors ligne ; aucun lien public (R-EX30).

public struct CeremoniePersonnel: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let titre: String
    public let lieu: String?
    public let aLieuLe: String
    public let etat: String
    public let invites: Int
    public init(id: String, titre: String, lieu: String? = nil, aLieuLe: String, etat: String, invites: Int = 0) {
        self.id = id; self.titre = titre; self.lieu = lieu; self.aLieuLe = aLieuLe; self.etat = etat; self.invites = invites
    }
}

public struct LigneCeremonie: Decodable, Equatable, Identifiable, Sendable {
    public let eleveId: String
    public let nom: String
    public let prenom: String
    public var id: String { eleveId }
}

/// `GET /examens/ceremonies/{id}/liste` : les élèves qui peuvent figurer sur la liste imprimable, et le nombre des autres.
public struct ListeCeremonie: Decodable, Equatable, Sendable {
    public let ceremonieId: String
    public let titre: String
    public let aLieuLe: String
    public let lignes: [LigneCeremonie]
    public let nonListes: Int
}

/// `GET /examens/ceremonies/{id}/reponses` : des nombres, aucune identité.
public struct ReponsesCeremonie: Decodable, Equatable, Sendable {
    public let ceremonieId: String
    public let etat: String
    public let invites: Int
    public let confirmees: Int
    public let declinees: Int
    public let attendues: Int
    public let accordsManquants: Int
    public let oppositions: Int
}

public struct NouvelleCeremonieBody: Encodable, Equatable, Sendable {
    public let titre: String
    public let lieu: String?
    public let aLieuLe: String
}

struct EtatCeremonieBody: Encodable, Sendable { let vers: String }
public struct CeremonieCreee: Decodable, Equatable, Sendable { public let id: String }

/// Une transition d'état proposée : code envoyé au serveur, libellé du bouton, phrase de confirmation.
public struct TransitionCeremonie: Equatable, Identifiable, Sendable {
    public let vers: String
    public let libelle: String
    public let confirmation: String
    public var id: String { vers }
}

public enum CeremoniesPersonnel {
    public static let titreMax = 160
    public static let mentionWeb = "L'invitation des élèves, les accords des responsables et les oppositions se gèrent sur le web."

    private static let paris = TimeZone(identifier: "Europe/Paris")!

    private static func instantDe(_ iso: String) -> Date? {
        let avecFraction = ISO8601DateFormatter()
        avecFraction.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        if let d = avecFraction.date(from: iso) { return d }
        let simple = ISO8601DateFormatter()
        simple.formatOptions = [.withInternetDateTime]
        return simple.date(from: iso)
    }

    public static func dateHeure(_ iso: String) -> String {
        guard let d = instantDe(iso) else { return iso }
        let f = DateFormatter()
        f.locale = Locale(identifier: "en_US_POSIX")
        f.timeZone = paris
        f.dateFormat = "dd/MM/yyyy 'à' HH:mm"
        return f.string(from: d)
    }

    public static func libelleEtat(_ e: String) -> String {
        switch e {
        case "convoquee": return "Convocations envoyées"
        case "tenue": return "Tenue"
        case "annulee": return "Annulée"
        default: return "En préparation"
        }
    }

    /// Les prochaines d'abord, puis les passées ; les cérémonies closes (tenues, annulées) à la fin.
    public static func ordonner(_ l: [CeremoniePersonnel]) -> [CeremoniePersonnel] {
        l.sorted {
            let (a, b) = (close($0), close($1))
            return a != b ? !a : $0.aLieuLe < $1.aLieuLe
        }
    }

    private static func close(_ c: CeremoniePersonnel) -> Bool { c.etat == "tenue" || c.etat == "annulee" }

    public static func detail(_ c: CeremoniePersonnel) -> String {
        let lieu = (c.lieu?.isEmpty == false) ? " · \(c.lieu!)" : ""
        let invites = c.invites == 1 ? "1 invité" : "\(c.invites) invités"
        return "\(dateHeure(c.aLieuLe))\(lieu) · \(invites) · \(libelleEtat(c.etat))"
    }

    /// Ce que le secrétariat peut faire ensuite ; le serveur refuse tout autre passage. Rien après « tenue » ou « annulée ».
    public static func transitions(_ etat: String) -> [TransitionCeremonie] {
        switch etat {
        case "preparee":
            return [
                TransitionCeremonie(vers: "convoquee", libelle: "Envoyer les convocations", confirmation: "La convocation apparaîtra dans l'espace des familles invitées ; aucun message n'est envoyé automatiquement. Envoyer maintenant ?"),
                TransitionCeremonie(vers: "annulee", libelle: "Annuler la cérémonie", confirmation: "L'annulation est définitive. Annuler la cérémonie ?"),
            ]
        case "convoquee":
            return [
                TransitionCeremonie(vers: "tenue", libelle: "Marquer comme tenue", confirmation: "La cérémonie sera close et les réponses ne changeront plus. Confirmer ?"),
                TransitionCeremonie(vers: "annulee", libelle: "Annuler la cérémonie", confirmation: "L'annulation est définitive. Elle apparaîtra dans l'espace des familles ; prévenez-les, aucun message n'est envoyé automatiquement. Annuler ?"),
            ]
        default: return []
        }
    }

    /// « 12 confirmée(s), 3 déclinée(s), 5 en attente, sur 20 invité(s) ».
    public static func resumeReponses(_ r: ReponsesCeremonie) -> String {
        "\(r.confirmees) confirmée(s), \(r.declinees) déclinée(s), \(r.attendues) en attente, sur \(r.invites) invité(s)"
    }

    /// Ce qui bloque la liste : accords de responsables manquants, oppositions. Vide si rien à signaler.
    public static func pointsDAttention(_ r: ReponsesCeremonie) -> [String] {
        var l: [String] = []
        if r.accordsManquants > 0 { l.append("\(r.accordsManquants) élève(s) mineur(s) sans accord de responsable : absents de la liste") }
        if r.oppositions > 0 { l.append("\(r.oppositions) opposition(s) déposée(s) : absentes de la liste") }
        return l
    }

    public static func resumeListe(_ l: ListeCeremonie) -> String {
        let reste = l.nonListes > 0 ? " (\(l.nonListes) non listé(s))" : ""
        return "\(l.lignes.count) élève(s) sur la liste\(reste)"
    }

    public static func nomComplet(_ l: LigneCeremonie) -> String { "\(l.prenom) \(l.nom)" }

    /// « 18/06/2027 » + « 15:00 » (heure de Paris) → instant UTC ; `nil` si illisible.
    public static func instant(date: String, heure: String) -> Date? {
        let f = DateFormatter()
        f.locale = Locale(identifier: "en_US_POSIX")
        f.timeZone = paris
        f.isLenient = false
        f.dateFormat = "dd/MM/yyyy H:mm"
        return f.date(from: "\(date.trimmingCharacters(in: .whitespaces)) \(heure.trimmingCharacters(in: .whitespaces))")
    }

    /// Erreur de saisie de la création, ou `nil`. Date « jj/mm/aaaa », heure « hh:mm », à venir.
    public static func erreurCreation(titre: String, lieu: String, date: String, heure: String, maintenant: Date = Date()) -> String? {
        let t = titre.trimmingCharacters(in: .whitespacesAndNewlines)
        let l = lieu.trimmingCharacters(in: .whitespacesAndNewlines)
        if t.isEmpty { return "Donne un titre à la cérémonie." }
        if t.count > titreMax || l.count > titreMax { return "Le titre et le lieu tiennent en 160 caractères." }
        guard let quand = instant(date: date, heure: heure) else { return "Date (jj/mm/aaaa) ou heure (hh:mm) illisible." }
        if quand < maintenant { return "La date de la cérémonie est déjà passée." }
        return nil
    }

    public static func corpsCreation(titre: String, lieu: String, date: String, heure: String) -> NouvelleCeremonieBody? {
        guard let quand = instant(date: date, heure: heure) else { return nil }
        let l = lieu.trimmingCharacters(in: .whitespacesAndNewlines)
        let f = ISO8601DateFormatter()
        f.formatOptions = [.withInternetDateTime]
        return NouvelleCeremonieBody(titre: titre.trimmingCharacters(in: .whitespacesAndNewlines), lieu: l.isEmpty ? nil : l, aLieuLe: f.string(from: quand))
    }

    /// Clés d'idempotence : le même geste rejoué après une coupure ne crée pas deux cérémonies ni deux envois.
    public static func intentionCreation(_ c: NouvelleCeremonieBody) -> String { "exa-ceremonie-creer:\(c.titre):\(c.aLieuLe)" }
    public static func intentionEtat(_ ceremonieId: String, _ vers: String) -> String { "exa-ceremonie-etat:\(ceremonieId):\(vers)" }
}

public extension ApiClient {
    func ceremoniesPersonnel() async throws -> [CeremoniePersonnel] { try await get("/examens/ceremonies") }
    func listeCeremonie(_ id: String) async throws -> ListeCeremonie { try await get("/examens/ceremonies/\(seg(id))/liste") }
    func reponsesCeremonie(_ id: String) async throws -> ReponsesCeremonie { try await get("/examens/ceremonies/\(seg(id))/reponses") }

    func creerCeremonie(_ corps: NouvelleCeremonieBody, cle: String? = nil) async throws -> CeremonieCreee {
        try decoder(try await envoyer("POST", "/examens/ceremonies", corps: try Self.encodeur.encode(corps), cle: cle))
    }

    func changerEtatCeremonie(_ id: String, vers: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/examens/ceremonies/\(seg(id))/etat", corps: try Self.encodeur.encode(EtatCeremonieBody(vers: vers)), cle: cle)
    }
}

// MARK: - Module (registre)

extension Module {
    /// « Cérémonies de remise » (socle 38, EX15) : créer, suivre les réponses, convoquer, clore.
    public static let ceremoniesPersonnel = Module(id: "ceremoniesPersonnel", titre: "Cérémonies de remise", ordre: 270, symbole: "calendar")
}

extension DeclarationModule {
    public static let ceremoniesPersonnel = DeclarationModule(.ceremoniesPersonnel) {
        $0.profil == .personnel && $0.a("examens.session_gerer")
    }
}
