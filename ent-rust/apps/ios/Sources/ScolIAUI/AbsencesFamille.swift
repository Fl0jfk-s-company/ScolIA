#if os(iOS)
import ScolIACore
import SwiftUI
import UniformTypeIdentifiers

/// Famille : annoncer une absence et joindre une pièce, miroir de `ecrans/AbsencesFamille.kt`.
struct ActionsAbsencesFamille: View {
    let modele: AppModele
    let enfant: EnfantFamille
    let recharger: () -> Void
    @State private var saisie = false
    @State private var message: String?
    @State private var episode: String?
    @State private var choix = false
    @State private var envoi = false
    @State private var erreur: String?
    @State private var version = 0

    var body: some View {
        Section {
            if let m = message { Text(m) }
            Button("Annoncer une absence") { message = nil; saisie = true }
        }
        .sheet(isPresented: $saisie) {
            SaisieAbsenceFamille(modele: modele, enfant: enfant) {
                saisie = false
                message = "Absence annoncée : la vie scolaire est prévenue."
                recharger()
            } annuler: { saisie = false }
        }
        Chargeur(modele: modele, cle: "episodes-\(enfant.id)#\(version)", charger: {
            Lecture(valeur: AbsencesFamille.aCompleter(try await modele.client!.episodesFamille(enfant.id)), horsLigne: false, horodatage: Date())
        }) { l, _ in
            if !l.isEmpty {
                Section("Joindre un justificatif") {
                    if let e = erreur { MessageErreur(texte: e) }
                    ForEach(l) { a in
                        Ligne(titre: a.jourDebut == a.jourFin ? "Le \(dateFr(a.jourDebut))" : "Du \(dateFr(a.jourDebut)) au \(dateFr(a.jourFin))",
                              detail: a.libelle)
                        Button("Choisir un fichier") { episode = a.id; choix = true }.disabled(envoi)
                    }
                }
            }
        }
        .fileImporter(isPresented: $choix, allowedContentTypes: [.image, .pdf]) { resultat in
            guard let id = episode, case .success(let url) = resultat else { return }
            Task { @MainActor in await deposer(url, episode: id) }
        }
    }

    @MainActor
    private func deposer(_ url: URL, episode id: String) async {
        envoi = true
        erreur = nil
        defer { envoi = false }
        do {
            let protege = url.startAccessingSecurityScopedResource()
            defer { if protege { url.stopAccessingSecurityScopedResource() } }
            let octets = try Data(contentsOf: url)
            if octets.count > AbsencesFamille.octetsMax {
                erreur = "Le fichier dépasse 8 Mo."
                return
            }
            let type = UTType(filenameExtension: url.pathExtension)?.preferredMIMEType ?? "application/octet-stream"
            let fichier = FichierPiece(nom: url.lastPathComponent, mimeType: type, contenuBase64: octets.base64EncodedString())
            _ = try await modele.cles.executer("piece:\(id):\(fichier.nom)", famille: "piece:\(id):") { k in
                try await modele.client!.joindrePiece(id, fichier: fichier, cle: k)
            }
            version += 1
            message = "Pièce envoyée à la vie scolaire."
            recharger()
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch {
            erreur = error.localizedDescription
        }
    }
}

private struct SaisieAbsenceFamille: View {
    let modele: AppModele
    let enfant: EnfantFamille
    let fait: () -> Void
    let annuler: () -> Void
    @State private var debut = SaisieAbsenceFamille.aujourdhui()
    @State private var fin = ""
    @State private var motif = ""
    @State private var commentaire = ""
    @State private var envoi = false
    @State private var erreur: String?

    private static func aujourdhui() -> String {
        let f = DateFormatter()
        f.locale = Locale(identifier: "en_US_POSIX")
        f.timeZone = TimeZone(identifier: "Europe/Paris")
        f.dateFormat = "yyyy-MM-dd"
        return f.string(from: Date())
    }

    var body: some View {
        NavigationStack {
            Form {
                TextField("Premier jour (AAAA-MM-JJ)", text: $debut)
                TextField("Dernier jour (vide : un seul jour)", text: $fin)
                Chargeur(modele: modele, cle: "absence-famille-motifs", charger: {
                    Lecture(valeur: AppelParent.motifsProposes(try await modele.client!.motifsAccueil()), horsLigne: false, horodatage: Date())
                }) { motifs, _ in
                    Picker("Motif", selection: $motif) {
                        Text("Choisir").tag("")
                        ForEach(motifs, id: \.code) { m in Text(m.libelle).tag(m.code) }
                    }
                }
                TextField("Commentaire (facultatif)", text: $commentaire, axis: .vertical).lineLimit(1...4)
                if let e = erreur { MessageErreur(texte: e) }
            }
            .navigationTitle("Absence de \(enfant.prenom)")
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Annuler", action: annuler).disabled(envoi) }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Envoyer") { Task { @MainActor in await envoyer() } }.disabled(envoi)
                }
            }
        }
    }

    @MainActor
    private func envoyer() async {
        erreur = AbsencesFamille.erreur(debutJour: debut, finJour: fin, motif: motif, commentaire: commentaire)
        guard let corps = AbsencesFamille.corps(eleveId: enfant.id, debutJour: debut, finJour: fin, motif: motif, commentaire: commentaire) else { return }
        envoi = true
        defer { envoi = false }
        do {
            _ = try await modele.cles.executer(AbsencesFamille.intention(corps)) { (k: String) in
                try await modele.client!.declarerAbsenceFamille(corps, cle: k)
            }
            fait()
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch {
            erreur = error.localizedDescription
        }
    }
}
#endif
