#if os(iOS)
import PhotosUI
import ScolIACore
import SwiftUI
import UIKit

private func lu<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

/// Exécute une écriture et rend le message à afficher.
@MainActor
private func action(_ modele: AppModele, _ bloc: () async throws -> String) async -> String? {
    do {
        return try await bloc()
    } catch ErreurApi.nonAuthentifie {
        modele.sessionPerdue()
    } catch ErreurApi.appliTropAncienne(let m) {
        modele.miseAJourRequise = m
    } catch is CancellationError {
    } catch {
        return error.localizedDescription
    }
    return nil
}

/// Image d'une photo, chargée avec la session.
private struct ImagePhotoEcole: View {
    let modele: AppModele
    let photo: PhotoClasse
    var eleveId: String?
    @State private var image: UIImage?
    @State private var echec = false

    var body: some View {
        Group {
            if let image {
                Image(uiImage: image).resizable().scaledToFit()
                    .accessibilityLabel(photo.legende.isEmpty ? "Photo de la classe" : photo.legende)
            } else {
                Text(echec ? "Image indisponible." : "Chargement de l'image…")
            }
        }
        .task(id: photo.id) {
            _ = await action(modele) {
                image = UIImage(data: try await modele.client!.imagePhotoClasse(photo.id, eleveId: eleveId))
                return ""
            }
            echec = image == nil
        }
    }
}

struct SectionMotFamillesEcole: View {
    let modele: AppModele
    let classe: ClasseEcole
    let jour: String
    @State private var corps = ""
    @State private var message: String?
    @State private var confirmer = false
    @State private var envoi = false

    var body: some View {
        Chargeur(modele: modele, cle: "ecole-mot:\(classe.id)", charger: {
            lu(try await modele.client!.classeEcole(classe.id, jour: jour))
        }) { (detail: ClasseDetailEcole, _) in
            Section("Un mot au carnet pour les \((detail.eleves ?? []).count) élèves") {
                TextField("Votre mot", text: $corps, axis: .vertical).lineLimit(4...12)
                Button("Envoyer aux familles") { confirmer = true }
                    .disabled(envoi || corps.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty || (detail.eleves ?? []).isEmpty)
                if let message { Text(message) }
            }
            .confirmationDialog("Envoyer ce mot aux familles ? Il ne pourra pas être repris.", isPresented: $confirmer, titleVisibility: .visible) {
                Button("Envoyer") {
                    envoi = true
                    let ids = (detail.eleves ?? []).map(\.id)
                    let texte = corps
                    Task {
                        message = await action(modele) {
                            let bilan = try await modele.cles.executer("ecole-mot:\(classe.id):\(texte.hashValue)") { (k: String) async throws -> MotClasseBilan in
                                try await modele.client!.motAuxFamilles(ids, corps: texte, cle: k)
                            }
                            corps = ""
                            return EcolePhotos.phraseBilan(bilan)
                        }
                        envoi = false
                    }
                }
            }
        }
    }
}

struct SectionPhotosEcole: View {
    let modele: AppModele
    let classe: ClasseEcole
    @State private var choix: PhotosPickerItem?
    @State private var image: Data?
    @State private var legende = ""
    @State private var coches: Set<String> = []
    @State private var atteste = false
    @State private var message: String?
    @State private var envoi = false
    @State private var essai = 0

    var body: some View {
        List {
            Section("Ajouter une photo") {
                Text("Visibles des seules familles de la classe, dans le respect du droit à l'image.").font(.footnote)
                PhotosPicker(image == nil ? "Choisir une photo" : "Photo choisie (changer)", selection: $choix, matching: .images)
                TextField("Légende (facultative)", text: $legende)
                Chargeur(modele: modele, cle: "ecole-photo-eleves:\(classe.id)", charger: {
                    lu(try await modele.client!.elevesPhotoClasse(classe.id))
                }) { eleves, _ in
                    ForEach(eleves) { e in
                        if e.autorise {
                            Toggle("\(e.prenom) \(e.nom)", isOn: Binding(
                                get: { coches.contains(e.eleveId) },
                                set: { if $0 { coches.insert(e.eleveId) } else { coches.remove(e.eleveId) } }))
                        } else {
                            Text("\(e.prenom) \(e.nom) : pas d'autorisation, ne doit pas apparaître").foregroundStyle(.red)
                        }
                    }
                }
                Toggle("Aucun autre enfant n'est reconnaissable.", isOn: $atteste)
                Button("Publier") { publier() }.disabled(envoi)
                if let message { Text(message) }
            }
            Section("Photos publiées") {
                Chargeur(modele: modele, cle: "ecole-photos:\(classe.id):\(essai)", charger: {
                    lu(try await modele.client!.photosClasse(classe.id))
                }) { photos, _ in
                    if photos.isEmpty { Text("Aucune photo publiée.") }
                    ForEach(photos) { p in
                        ImagePhotoEcole(modele: modele, photo: p)
                        Text("\(p.legende) (\(String(p.publieeLe.prefix(10))))")
                        if !p.visibleFamilles { Text("Autorisation retirée : les familles ne la voient plus.").foregroundStyle(.red) }
                        Button("Retirer", role: .destructive) {
                            Task {
                                message = await action(modele) {
                                    try await modele.client!.retirerPhotoClasse(p.id)
                                    essai += 1
                                    return "Photo retirée et effacée."
                                }
                            }
                        }
                    }
                }
            }
        }
        .onChange(of: choix) { _, item in
            Task {
                // Ré-encodée en JPEG : le format d'origine du téléphone (HEIC) n'est pas accepté.
                let donnees = try? await item?.loadTransferable(type: Data.self)
                image = donnees.flatMap { UIImage(data: $0)?.jpegData(compressionQuality: 0.8) }
                atteste = false
                message = nil
            }
        }
    }

    private func publier() {
        if let refus = EcolePhotos.erreur(image: image != nil, legende: legende, attestation: atteste) {
            message = refus
            return
        }
        guard let donnees = image else { return }
        envoi = true
        Task {
            message = await action(modele) {
                _ = try await modele.cles.executer("ecole-photo:\(classe.id):\(donnees.hashValue):\(legende.hashValue)") { (k: String) async throws -> PhotoClasse in
                    try await modele.client!.publierPhotoClasse(classe.id, legende: legende, mimeType: "image/jpeg", image: donnees, eleves: Array(coches), attestation: atteste, cle: k)
                }
                choix = nil
                image = nil
                legende = ""
                coches = []
                atteste = false
                essai += 1
                return "Photo publiée aux familles de la classe."
            }
            envoi = false
        }
    }
}

/// Photos de la classe de l'enfant, pour sa famille.
struct PhotosFamilleEcole: View {
    let modele: AppModele
    let eleveId: String

    var body: some View {
        Chargeur(modele: modele, cle: "fam-photos:\(eleveId)", charger: {
            lu(try await modele.client!.photosClasseFamille(eleveId))
        }) { photos, _ in
            if !photos.isEmpty {
                Section("Photos de la classe") {
                    Text("Réservées aux familles de la classe : merci de ne pas les rediffuser.").font(.footnote)
                    ForEach(photos) { p in
                        ImagePhotoEcole(modele: modele, photo: p, eleveId: eleveId)
                        Text("\(p.legende) (\(String(p.publieeLe.prefix(10))))")
                    }
                }
            }
        }
    }
}
#endif
