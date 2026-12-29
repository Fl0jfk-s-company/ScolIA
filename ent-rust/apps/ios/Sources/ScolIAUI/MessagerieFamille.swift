#if os(iOS)
import PDFKit
import ScolIACore
import SwiftUI
import UIKit

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

/// Nouveau message d'une famille ou d'un élève : mêmes routes et mêmes destinataires que sur le web, envoi confirmé.
struct EcranNouveauMessage: View {
    let modele: AppModele
    let profil: Profil
    let eleveId: String?
    let envoye: (String) -> Void
    @Environment(\.dismiss) private var fermer
    @State private var enfantId: String?
    @State private var sujet = ""
    @State private var corps = ""
    @State private var confirmer = false
    @State private var enCours = false
    @State private var erreur: String?

    private var concerne: String? { profil == .eleve ? eleveId : enfantId }

    var body: some View {
        Form {
            Section {
                if profil == .eleve {
                    Text(eleveId == nil ? MessagerieFamille.sansEleve : "Ce message concerne : vous.")
                } else {
                    Chargeur(modele: modele, cle: "enfants-messagerie", charger: { direct(try await modele.client!.enfantsMessagerie()) }) { enfants, _ in
                        if enfants.isEmpty { Text(MessagerieFamille.sansEnfant) }
                        Picker("Enfant concerné", selection: $enfantId) {
                            ForEach(enfants) { e in Text("\(e.prenom) \(e.nom)").tag(Optional(e.id)) }
                        }
                        .pickerStyle(.inline)
                        .onAppear { if enfants.count == 1 { enfantId = enfants[0].id } }
                    }
                }
            } footer: {
                Text("Destinataires : \(MessagerieFamille.destinataires)")
            }
            Section {
                TextField("Objet", text: $sujet)
                TextField("Message", text: $corps, axis: .vertical).lineLimit(4...12)
                if let e = erreur { MessageErreur(texte: e) }
                Button("Relire et envoyer") {
                    erreur = EcrireFamille.erreur(sujet, corps)
                    if erreur == nil { confirmer = true }
                }
                .disabled(concerne == nil || enCours)
            }
        }
        .navigationTitle("Nouveau message")
        .confirmationDialog("Envoyer ce message ?", isPresented: $confirmer, titleVisibility: .visible) {
            Button("Envoyer") { envoyer() }
        } message: {
            Text("\(EcrireFamille.net(sujet))\n\n\(String(EcrireFamille.net(corps).prefix(300)))")
        }
    }

    private func envoyer() {
        guard let id = concerne else { return }
        enCours = true // pas de double envoi
        let body = EcrireFamille.corps(eleveId: id, sujet: sujet, message: corps)
        Task { @MainActor in
            defer { enCours = false }
            erreur = nil
            do {
                let r = try await modele.cles.executer(MessagerieFamille.intention(body)) { k in try await modele.client!.ecrireALaFamille(body, cle: k) }
                envoye(MessagerieFamille.libelleEnvoye(r))
                fermer()
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch ErreurApi.horsLigne {
                erreur = EcrireFamille.messageCoupure
            } catch {
                erreur = error.localizedDescription
            }
        }
    }
}

/// Pièce jointe reçue, affichée dans l'appli (en mémoire, aucune copie durable).
struct VisionneusePiece: View {
    let modele: AppModele
    let piece: MsgPiece

    var body: some View {
        VisionneuseFichier(modele: modele, nom: piece.nom, mimeType: piece.mimeType ?? "") {
            try await modele.client!.octetsPieceMessage(piece.id)
        }
    }
}

/// Lecture en mémoire d'un fichier joint (message, travail du cahier) : PDF, image ou texte.
struct VisionneuseFichier: View {
    let modele: AppModele
    let nom: String
    let mimeType: String
    let charger: () async throws -> Data
    @State var pdf: PDFDocument?
    @State var image: UIImage?
    @State var texte: String?
    @State var erreur: String?

    var body: some View {
        Group {
            if let p = pdf {
                VueSurPdf(document: p)
            } else if let i = image {
                ScrollView { Image(uiImage: i).resizable().scaledToFit().accessibilityLabel(nom) }
            } else if let t = texte {
                ScrollView { Text(t).frame(maxWidth: .infinity, alignment: .leading).padding() }
            } else if let e = erreur {
                Form { MessageErreur(texte: e) }
            } else {
                ProgressView("Ouverture de la pièce jointe…")
            }
        }
        .navigationTitle(nom)
        .navigationBarTitleDisplayMode(.inline)
        .masqueSiCapture()
        .task { await ouvrir() }
    }

    @MainActor
    private func ouvrir() async {
        do {
            let d = try await charger()
            switch PiecesMessage.genre(mimeType) {
            case .pdf: pdf = PDFDocument(data: d)
            case .image: image = UIImage(data: d)
            case .texte: texte = String(data: d, encoding: .utf8)
            case .autre: break
            }
            if pdf == nil && image == nil && texte == nil { erreur = PiecesMessage.illisible }
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.horsLigne {
            erreur = "Connexion impossible : la pièce jointe n'a pas pu être ouverte."
        } catch ErreurApi.introuvable {
            erreur = PiecesMessage.introuvable
        } catch {
            erreur = error.localizedDescription
        }
    }
}
#endif
