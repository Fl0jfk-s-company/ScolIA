#if os(iOS)
import ScolIACore
import SwiftUI

/// « À faire » (socle 29), miroir de `AFaire.kt` : mes démarches avec l'action en deux gestes (aperçu, puis confirmation) et,
/// pour le personnel, « Mes files » (prendre ou relâcher une tâche). Rien en cache hors ligne.
struct EcranAFaire: View {
    let modele: AppModele
    let profil: Profil
    @State private var fileOuverte: String?
    @State private var ouverte: TacheAFaire?
    @State private var version = 0

    var body: some View {
        if let code = fileOuverte {
            FileOuverte(modele: modele, code: code) { fileOuverte = nil }
        } else {
            List {
                Chargeur(modele: modele, cle: "afaire-\(version)", charger: {
                    Lecture(valeur: try await modele.client!.aFaire(), horsLigne: false, horodatage: Date())
                }) { l, _ in
                    // Les pièces demandées se déposent ici même.
                    if (l.taches ?? []).contains(where: { $0.nature == AFaire.naturePiece }) { SectionPiecesDossier(modele: modele) }
                    Section {
                        Text(AFaire.resume(l))
                        if let m = l.mention { Text(m).font(Academie.police(.footnote)).foregroundStyle(.secondary) }
                        ForEach(l.taches ?? []) { t in
                            VStack(alignment: .leading) {
                                Ligne(titre: t.titre ?? "", detail: AFaire.detail(t))
                                if AFaire.estCarte(t) {
                                    Button(t.action?.libelle ?? "Voir") { ouverte = t }
                                } else if t.nature != AFaire.naturePiece, let lien = AFaire.libelleLien(t) {
                                    Text("\(lien) (à ouvrir sur le web)").font(Academie.police(.footnote)).foregroundStyle(.secondary)
                                }
                            }
                        }
                    }
                }
                if profil == .personnel { MesFiles(modele: modele) { fileOuverte = $0 } }
            }
            .navigationTitle("À faire")
            .masqueSiCapture()
            .sheet(item: $ouverte) { t in
                ActionAFaireVue(modele: modele, tache: t) { ouverte = nil; version += 1 }
            }
        }
    }
}

/// Aperçu puis confirmation : jamais d'action sans avoir lu ce qui va se passer.
private struct ActionAFaireVue: View {
    let modele: AppModele
    let tache: TacheAFaire
    let fini: () -> Void
    @State private var apercu: ApercuAFaire?
    @State private var decision: String?
    @State private var motif = ""
    @State private var erreur: String?
    @State private var envoi = false

    var body: some View {
        NavigationStack {
            Form {
                if let a = apercu {
                    Section { Text(a.texte ?? "") }
                    ForEach(a.champs ?? [], id: \.code) { c in
                        if let ch = c.choix, !ch.isEmpty {
                            Picker((c.libelle ?? "") + (c.obligatoire == true ? " *" : ""), selection: $decision) {
                                Text("Choisir").tag(String?.none)
                                ForEach(ch, id: \.self) { Text($0).tag(String?.some($0)) }
                            }
                        } else {
                            TextField((c.libelle ?? "") + (c.obligatoire == true ? " *" : ""), text: $motif)
                        }
                    }
                    if let e = erreur { MessageErreur(texte: e) }
                    Button("Confirmer") { Task { await envoyer(a) } }
                        .disabled(envoi || !AFaire.peutConfirmer(a, decision: decision, motif: motif))
                } else if let e = erreur {
                    MessageErreur(texte: e)
                } else {
                    ProgressView("Chargement…")
                }
            }
            .navigationTitle(tache.titre ?? "")
            .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Fermer", action: fini) } }
        }
        .task { await charger() }
    }

    @MainActor
    private func charger() async {
        do { apercu = try await modele.client!.apercuAFaire(tache.id) } catch ErreurApi.nonAuthentifie { modele.sessionPerdue() } catch ErreurApi.appliTropAncienne(let m) { modele.miseAJourRequise = m } catch { erreur = error.localizedDescription }
    }

    @MainActor
    private func envoyer(_ a: ApercuAFaire) async {
        envoi = true
        erreur = nil
        defer { envoi = false }
        let corps = AFaire.execution(a, decision: decision, motif: motif)
        do {
            _ = try await modele.cles.executer("afaire:\(tache.id):\(corps.decision ?? "")") { (k: String) async throws -> ResultatAFaire in
                try await modele.client!.executerAFaire(tache.id, corps, cle: k)
            }
            fini()
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch {
            erreur = error.localizedDescription
        }
    }
}

private struct MesFiles: View {
    let modele: AppModele
    let ouvrir: (String) -> Void

    var body: some View {
        Chargeur(modele: modele, cle: "afaire-files", charger: {
            Lecture(valeur: try await modele.client!.mesFilesAFaire(), horsLigne: false, horodatage: Date())
        }) { f, _ in
            if !(f.tuiles ?? []).isEmpty {
                Section("Mes files") {
                    ForEach(f.tuiles ?? [], id: \.code) { t in
                        Button { ouvrir(t.code) } label: { Ligne(titre: t.libelle ?? "", detail: AFaire.resumeTuile(t)) }
                            .buttonStyle(.plain)
                    }
                }
            }
        }
    }
}

private struct FileOuverte: View {
    let modele: AppModele
    let code: String
    let retour: () -> Void
    @State private var version = 0
    @State private var erreur: String?

    var body: some View {
        List {
            Section { Button("Retour", action: retour) }
            if let e = erreur { Section { MessageErreur(texte: e) } }
            Chargeur(modele: modele, cle: "afaire-file-\(code)-\(version)", charger: {
                Lecture(valeur: try await modele.client!.fileAFaire(code), horsLigne: false, horodatage: Date())
            }) { f, _ in
                Section(f.libelle ?? "") {
                    ForEach(f.taches ?? []) { t in
                        VStack(alignment: .leading) {
                            Ligne(titre: t.titre ?? "", detail: AFaire.detailFile(t))
                            if AFaire.peutRelacher(t) || AFaire.peutPrendre(t) {
                                Button(AFaire.peutRelacher(t) ? "Relâcher" : "Prendre en charge") { Task { await geste(t) } }
                            }
                        }
                    }
                }
            }
        }
        .navigationTitle("File")
        .masqueSiCapture()
    }

    @MainActor
    private func geste(_ t: TacheFile) async {
        erreur = nil
        do {
            if AFaire.peutRelacher(t) {
                _ = try await modele.cles.executer("afaire-relacher:\(t.id)") { (k: String) async throws -> Bool in try await modele.client!.relacherAFaire(t.id, cle: k); return true }
            } else {
                _ = try await modele.cles.executer("afaire-prendre:\(t.id)") { (k: String) async throws -> Bool in try await modele.client!.prendreAFaire(t.id, cle: k); return true }
            }
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch {
            erreur = error.localizedDescription
        }
        version += 1
    }
}

/// Écran du module (registre).
let ecranAFaire = EcranDeclare(.aFaire) { EcranAFaire(modele: $0.modele, profil: $0.espace.profil) }
#endif
