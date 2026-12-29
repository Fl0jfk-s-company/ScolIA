#if os(iOS)
import AVFoundation
import ScolIACore
import SwiftUI

/// Informations de l'établissement (socle 17), miroir de `Annonces.kt` : le fil adressé à la personne, puis une information en
/// entier ; l'ouverture pose l'accusé de lecture. Rédiger et publier restent sur le web. Rien en cache hors ligne.
struct EcranAnnonces: View {
    let modele: AppModele
    @State private var ouverte: String?
    @State private var version = 0

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "annonces-\(version)", charger: {
                Lecture(valeur: ScolIACore.Annonces.ordonner(try await modele.client!.filAnnonces()), horsLigne: false, horodatage: Date())
            }) { l, _ in
                if let p = l.first(where: { $0.id == ouverte }) {
                    DetailAnnonce(modele: modele, publication: p) { ouverte = nil; version += 1 }
                } else {
                    Section { Text(ScolIACore.Annonces.resume(l)) }
                    Section {
                        ForEach(l) { p in
                            Button { ouverte = p.id } label: { Ligne(titre: p.titre ?? "", detail: ScolIACore.Annonces.detail(p)) }
                                .buttonStyle(.plain)
                        }
                    }
                }
            }
        }
        .navigationTitle("Informations")
        .masqueSiCapture()
    }
}

private struct DetailAnnonce: View {
    let modele: AppModele
    let publication: PublicationFil
    let retour: () -> Void
    @State private var envoi = false
    @State private var erreur: String?

    var body: some View {
        Group {
            Section { Button("Retour aux informations", action: retour) }
            Section(publication.titre ?? "") {
                Text(ScolIACore.Annonces.detail(publication, avecEtat: false)).foregroundStyle(.secondary)
                Text(ScolIACore.Annonces.texte(publication))
                EcouteAnnonce(texte: (publication.titre ?? "") + ".\n" + ScolIACore.Annonces.texte(publication))
            }
            if let etat = ScolIACore.Annonces.libellePrise(publication) {
                Section {
                    Text(etat)
                    if ScolIACore.Annonces.priseAFaire(publication) {
                        Button("J'ai pris connaissance") { Task { await prendreConnaissance() } }
                            .disabled(envoi)
                        if let erreur { Text(erreur).foregroundStyle(.red) }
                    }
                }
            }
            if publication.nature == "campagne" {
                ReponsesAttendues(modele: modele, publication: publication.id)
            }
        }
        .task { await accuser() }
    }

    /// Geste explicite, horodaté par le serveur ; vaut pour cette version seulement.
    @MainActor
    private func prendreConnaissance() async {
        envoi = true
        erreur = nil
        defer { envoi = false }
        do {
            _ = try await modele.cles.executer("annonce-prise:\(publication.id)") { (k: String) async throws -> PriseConnaissance in
                try await modele.client!.prendreConnaissance(publication.id, cle: k)
            }
            retour()
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch {
            erreur = "Prise de connaissance non enregistrée."
        }
    }

    /// L'accusé est posé à l'ouverture, une seule fois ; un échec ne bloque pas la lecture.
    @MainActor
    private func accuser() async {
        guard publication.lue != true else { return }
        do {
            _ = try await modele.cles.executer("annonce-lue:\(publication.id)") { (k: String) async throws -> AccuseLecture in
                try await modele.client!.accuserLecture(publication.id, cle: k)
            }
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch {
            // Accusé non enregistré : la prochaine ouverture le reposera.
        }
    }
}

/// AN4 : ce que la campagne attend encore de chaque enfant ; la réponse se fait dans le module qui la porte.
private struct ReponsesAttendues: View {
    let modele: AppModele
    let publication: String

    var body: some View {
        Chargeur(modele: modele, cle: "annonce-attentes-\(publication)", charger: {
            Lecture(valeur: ScolIACore.Annonces.attentesDe(try await modele.client!.mesAttentes(), publication), horsLigne: false, horodatage: Date())
        }) { l, _ in
            if !l.isEmpty {
                Section("Réponses attendues") {
                    ForEach(l) { a in
                        VStack(alignment: .leading) {
                            Text(ScolIACore.Annonces.libelleAttente(a))
                            if a.etat != "fait", let ou = ScolIACore.Annonces.ouRepondre(a.typeAttente) {
                                Text(ou).foregroundStyle(.secondary)
                            }
                        }
                    }
                }
            }
        }
    }
}

/// ANN-194 : lecture à voix haute par la synthèse vocale de l'appareil.
private struct EcouteAnnonce: View {
    let texte: String
    @State private var voix = AVSpeechSynthesizer()
    @State private var parle = false

    var body: some View {
        Button(parle ? "Arrêter la lecture" : "Écouter") {
            if parle {
                voix.stopSpeaking(at: .immediate)
            } else {
                let phrase = AVSpeechUtterance(string: texte)
                phrase.voice = AVSpeechSynthesisVoice(language: "fr-FR")
                voix.speak(phrase)
            }
            parle.toggle()
        }
        .onDisappear { voix.stopSpeaking(at: .immediate) }
    }
}

/// Écran du module (registre).
let ecranAnnonces = EcranDeclare(.annonces) { EcranAnnonces(modele: $0.modele) }
#endif
