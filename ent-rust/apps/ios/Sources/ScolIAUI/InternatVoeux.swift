#if os(iOS)
import ScolIACore
import SwiftUI

let ecranInternatVoeux = EcranDeclare(.internatVoeux) { EcranInternatVoeux(modele: $0.modele) }

// « Internat : vœux de cohabitation » (socle 41, famille), miroir d'`InternatVoeux.kt` : jusqu'à trois camarades de classe, du
// préféré au moins souhaité. Le serveur ne propose que des camarades internes de la même classe et refuse tout autre choix.
// Rien en cache hors ligne ; les séparations et l'acceptation de chambre restent sur le web.

struct EcranInternatVoeux: View {
    let modele: AppModele

    var body: some View {
        List {
            Section { Text(InternatVoeux.explication) }
            Chargeur(modele: modele, cle: "internat-voeux-annees", charger: {
                Lecture(valeur: InternatVoeux.ordonner(try await modele.client!.anneesVoeuxFamille()), horsLigne: false, horodatage: Date())
            }) { l, _ in
                if l.isEmpty { Text(InternatVoeux.aucuneAnnee) }
                ForEach(l) { VoeuxEnfant(modele: modele, a: $0) }
            }
            Section { Text(InternatVoeux.mentionWeb).font(Academie.police(.footnote)).foregroundStyle(.secondary) }
        }
        .navigationTitle("Vœux de cohabitation")
        .masqueSiCapture()
    }
}

private struct VoeuxEnfant: View {
    let modele: AppModele
    let a: VoeuxAnneeFamille

    var body: some View {
        Section("\(a.prenom) · \(InternatVoeux.libelleAnnee(a))") {
            Chargeur(modele: modele, cle: "internat-voeux-\(a.eleveId)-\(a.anneeId)", charger: {
                Lecture(valeur: try await modele.client!.voeuxFamille(a.anneeId, a.eleveId), horsLigne: false, horodatage: Date())
            }) { v, recharger in
                Saisie(modele: modele, a: a, v: v, recharger: recharger)
            }
        }
    }
}

private struct Saisie: View {
    let modele: AppModele
    let a: VoeuxAnneeFamille
    let v: VoeuxFamille
    let recharger: () -> Void
    @State private var choix: [String]
    @State private var confirmer = false
    @State private var envoi = false
    @State private var message: String?
    @State private var erreur: String?

    init(modele: AppModele, a: VoeuxAnneeFamille, v: VoeuxFamille, recharger: @escaping () -> Void) {
        self.modele = modele; self.a = a; self.v = v; self.recharger = recharger
        _choix = State(initialValue: InternatVoeux.choixInitiaux(v))
    }

    var body: some View {
        Group {
            if v.tousCamarades.isEmpty {
                Text(InternatVoeux.aucunCamarade)
            } else {
                Text(InternatVoeux.resume(v, choix))
                ForEach(Array(choix.enumerated()), id: \.element) { i, id in
                    VStack(alignment: .leading) {
                        Text(InternatVoeux.ligneChoix(v, id, i + 1)).font(Academie.police(.headline))
                        if i > 0 {
                            Button("Passer au rang \(i)") { choix = InternatVoeux.monter(choix, id) }.disabled(envoi)
                        }
                        Button("Retirer \(InternatVoeux.nomDe(v, id) ?? "ce camarade")", role: .destructive) { choix = InternatVoeux.retirer(choix, id) }
                            .disabled(envoi)
                    }
                }
                ForEach(InternatVoeux.proposables(v, choix)) { c in
                    Button("Ajouter \(InternatVoeux.nom(c))") { choix = InternatVoeux.ajouter(choix, c.eleveId) }.disabled(envoi)
                }
                if let e = erreur { MessageErreur(texte: e) }
                if let m = message { Text(m) }
                Button("Enregistrer les vœux") { confirmer = true }
                    .buttonStyle(.borderedProminent)
                    .disabled(envoi || !InternatVoeux.modifie(v, choix))
            }
        }
        .confirmationDialog("Enregistrer les vœux ?", isPresented: $confirmer, titleVisibility: .visible) {
            Button("Enregistrer") { Task { await enregistrer() } }
        } message: {
            Text("\(a.prenom) : \(InternatVoeux.resume(v, choix)) Ce sont des souhaits : l'internat décide de la répartition.")
        }
    }

    @MainActor
    private func enregistrer() async {
        envoi = true
        erreur = nil
        message = nil
        defer { envoi = false; confirmer = false }
        do {
            let corps = InternatVoeux.corps(a, choix)
            _ = try await modele.cles.executer(InternatVoeux.intention(a, choix), famille: InternatVoeux.famille(a)) { (k: String) async throws -> VoeuxFamille in
                try await modele.client!.saisirVoeuxFamille(corps, cle: k)
            }
            message = InternatVoeux.enregistre
            recharger()
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch {
            erreur = error.localizedDescription
        }
    }
}
#endif
