#if os(iOS)
import PhotosUI
import ScolIACore
import SwiftUI
import UIKit

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

let ecranRegieAvances = EcranDeclare(.regieAvances) { EcranRegieAvances(modele: $0.modele) }

/// Taille maximale de la photo envoyée, alignée sur le serveur (qui reste juge).
private let photoMaxOctets = 10 * 1024 * 1024

/// Lit la photo choisie et la recompresse en JPEG ; `nil` si elle est illisible ou trop lourde.
private func fichierDepuis(_ item: PhotosPickerItem) async -> FichierRegie? {
    guard let brut = try? await item.loadTransferable(type: Data.self), let image = UIImage(data: brut),
          let jpeg = image.jpegData(compressionQuality: 0.7), !jpeg.isEmpty, jpeg.count <= photoMaxOctets else { return nil }
    return FichierRegie(nom: "justificatif.jpg", mimeType: "image/jpeg", contenuBase64: jpeg.base64EncodedString())
}

private func dateDuJour() -> String {
    let f = DateFormatter()
    f.calendar = Calendar(identifier: .gregorian)
    f.locale = Locale(identifier: "en_US_POSIX")
    f.timeZone = TimeZone(identifier: "Europe/Paris")
    f.dateFormat = "yyyy-MM-dd"
    return f.string(from: Date())
}

@MainActor
private func traiter(_ error: Error, _ modele: AppModele, _ coupure: String) -> String? {
    switch error {
    case ErreurApi.nonAuthentifie: modele.sessionPerdue(); return nil
    case ErreurApi.appliTropAncienne(let m): modele.miseAJourRequise = m; return nil
    case ErreurApi.horsLigne: return coupure
    default: return error.localizedDescription
    }
}

/// Régie d'avances (socle 48, CG4b) : le régisseur voit sa régie, saisit une petite dépense et photographie le justificatif dans le délai
/// (48 h par défaut). Création, avance, validation et clôture : web. Le serveur juge tout (plafond, espèces attendues, délai, droits).
struct EcranRegieAvances: View {
    let modele: AppModele
    @State private var version = 0

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "regie-\(version)", charger: { direct(try await modele.client!.regiesAvances()) }) { regies, _ in
                if regies.isEmpty { Text("Aucune régie ne t'est confiée.") }
                ForEach(regies) { r in RegieVue(modele: modele, regie: r) { version += 1 } }
            }
        }
        .navigationTitle("Régie d'avances")
    }
}

private struct RegieVue: View {
    let modele: AppModele
    let regie: RegieMobile
    let apres: () -> Void

    var body: some View {
        Section("\(regie.code) — \(regie.libelle)") {
            Text(RegieAvances.resume(regie))
            if let a = RegieAvances.alerte(regie) { Text(a).foregroundStyle(.red) }
        }
        if regie.etat == "active" && regie.avanceConsentie {
            NouvelleDepenseVue(modele: modele, regie: regie, apres: apres)
        }
        Section("Mes dépenses") {
            Chargeur(modele: modele, cle: "regie-depenses-\(regie.id)-\(regie.nbAJustifier)-\(regie.especesAttenduesCentimes)",
                     charger: { direct(try await modele.client!.depensesRegie(regie.id)) }) { liste, _ in
                if liste.isEmpty { Text("Aucune dépense.") }
                ForEach(liste) { d in DepenseVue(modele: modele, depense: d, apres: apres) }
            }
        }
    }
}

private struct DepenseVue: View {
    let modele: AppModele
    let depense: DepenseRegieMobile
    let apres: () -> Void
    @State private var choix: PhotosPickerItem?
    @State private var envoi = false
    @State private var erreur: String?

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            Ligne(titre: "\(depense.numero) · \(RegieAvances.euros(depense.montantCentimes)) · \(depense.libelle)",
                  detail: [RegieAvances.detail(depense), depense.etat == "a_justifier" ? "à justifier avant le \(dateFr(String(depense.echeanceJustificatif.prefix(10))))" : ""]
                      .filter { !$0.isEmpty }.joined(separator: " — "),
                  droite: RegieAvances.libelleEtat(depense.etat))
            if let erreur { Text(erreur).foregroundStyle(.red) }
            if RegieAvances.justifiable(depense) {
                PhotosPicker(selection: $choix, matching: .images) {
                    Text(depense.aJustificatif ? "Remplacer la photo du justificatif" : "Photographier le justificatif")
                }
                .disabled(envoi)
            }
        }
        .onChange(of: choix) { _, item in
            guard let item else { return }
            Task { await deposer(item) }
        }
    }

    @MainActor
    private func deposer(_ item: PhotosPickerItem) async {
        envoi = true
        erreur = nil
        defer { envoi = false; choix = nil }
        guard let fichier = await fichierDepuis(item) else { erreur = "Cette photo est illisible ou dépasse 10 Mo."; return }
        do {
            _ = try await modele.cles.executer("regie-justificatif:\(depense.id):\(fichier.contenuBase64.hashValue)") { (k: String) async throws -> Bool in
                _ = try await modele.client!.deposerJustificatifRegie(depense.id, fichier, cle: k)
                return true
            }
            apres()
        } catch {
            erreur = traiter(error, modele, "Pas de réseau : la photo n'est pas partie. Réessaie, elle ne sera pas déposée deux fois.")
        }
    }
}

/// Saisie d'une dépense : montant, objet, commerçant (facultatif), photo du ticket (facultative maintenant). Clé d'idempotence par saisie.
private struct NouvelleDepenseVue: View {
    let modele: AppModele
    let regie: RegieMobile
    let apres: () -> Void
    @State private var montant = ""
    @State private var objet = ""
    @State private var commercant = ""
    @State private var choix: PhotosPickerItem?
    @State private var photo: FichierRegie?
    @State private var envoi = false
    @State private var erreur: String?

    var body: some View {
        Section("Saisir une dépense (jusqu'à \(RegieAvances.euros(regie.disponibleDepenseCentimes)))") {
            if let erreur { Text(erreur).foregroundStyle(.red) }
            TextField("Montant (€)", text: $montant).keyboardType(.decimalPad)
            TextField("Objet de la dépense", text: $objet)
            TextField("Commerçant (facultatif)", text: $commercant)
            PhotosPicker(selection: $choix, matching: .images) {
                Text(photo == nil ? "Joindre la photo du ticket" : "Photo jointe : changer")
            }
            Button("Enregistrer la dépense") { Task { await envoyer() } }
                .disabled(envoi || !RegieAvances.depenseValide(montant: montant, objet: objet))
        }
        .onChange(of: choix) { _, item in
            guard let item else { return }
            Task {
                if let f = await fichierDepuis(item) { photo = f; erreur = nil } else { erreur = "Cette photo est illisible ou dépasse 10 Mo." }
            }
        }
    }

    @MainActor
    private func envoyer() async {
        guard let centimes = RegieAvances.centimes(montant) else { return }
        envoi = true
        erreur = nil
        defer { envoi = false }
        let o = objet.trimmingCharacters(in: .whitespacesAndNewlines)
        let c = commercant.trimmingCharacters(in: .whitespacesAndNewlines)
        let jour = dateDuJour()
        let corps = SaisirDepenseRegie(dateDepense: jour, montantCentimes: centimes, libelle: o, commercant: c.isEmpty ? nil : c, fichier: photo)
        do {
            _ = try await modele.cles.executer("regie-depense:\(regie.id):\(jour):\(centimes):\(o)") { (k: String) async throws -> Bool in
                _ = try await modele.client!.saisirDepenseRegie(regie.id, corps, cle: k)
                return true
            }
            montant = ""; objet = ""; commercant = ""; photo = nil; choix = nil
            apres()
        } catch {
            erreur = traiter(error, modele, "Pas de réseau : la dépense n'est pas partie. Réessaie, elle ne sera pas saisie deux fois.")
        }
    }
}
#endif
