#if os(iOS)
import ScolIACore
import SwiftUI

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

let ecranNotifications = EcranDeclare(.notifications) { EcranNotifications(modele: $0.modele) }

/// Préférences de notification (socle 8), miroir de `Notifications.kt` : canaux, résumé quotidien, heures calmes et mes
/// derniers envois. Chaque personne règle les siennes ; le serveur valide. Rien en cache hors ligne.
struct EcranNotifications: View {
    let modele: AppModele

    var body: some View {
        Form {
            Chargeur(modele: modele, cle: "notifications", charger: {
                let prefs = try await modele.client!.mesPreferencesNotif()
                let envois = try await modele.client!.mesEnvoisNotif()
                return direct((prefs, envois))
            }) { donnees, _ in
                Reglages(modele: modele, depart: donnees.0)
                Section("Mes derniers envois") {
                    if donnees.1.isEmpty { Text("Aucun envoi récent.") }
                    ForEach(donnees.1.prefix(30)) { e in
                        VStack(alignment: .leading) {
                            Text(e.titre)
                            Text(Notifications.libelleEnvoi(e)).font(.subheadline).foregroundStyle(.secondary)
                        }
                        .accessibilityElement(children: .combine)
                    }
                }
            }
        }
        .navigationTitle("Mes notifications")
        .masqueSiCapture()
    }
}

private struct Reglages: View {
    let modele: AppModele
    @State private var base: PreferencesNotif
    @State private var email: Bool
    @State private var sms: Bool
    @State private var push: Bool
    @State private var resume: String
    @State private var debut: String
    @State private var fin: String
    @State private var envoi = false
    @State private var erreur: String?
    @State private var enregistre = false

    init(modele: AppModele, depart p: PreferencesNotif) {
        self.modele = modele
        _base = State(initialValue: p)
        _email = State(initialValue: p.email); _sms = State(initialValue: p.sms); _push = State(initialValue: p.push)
        _resume = State(initialValue: p.resume)
        _debut = State(initialValue: p.calmeDebut.map(Notifications.heure) ?? "")
        _fin = State(initialValue: p.calmeFin.map(Notifications.heure) ?? "")
    }

    private var erreurCalme: String? { Notifications.erreurCalme(debut: debut, fin: fin) }
    private var nouveau: PreferencesNotif {
        Notifications.corps(email: email, sms: sms, push: push, resume: resume, debut: erreurCalme == nil ? debut : "", fin: erreurCalme == nil ? fin : "")
    }

    var body: some View {
        Section("Canaux") {
            Toggle("E-mail", isOn: $email).disabled(envoi)
            Toggle("Notification sur le téléphone", isOn: $push).disabled(envoi)
            Toggle(isOn: $sms) {
                VStack(alignment: .leading) {
                    Text("SMS")
                    Text("Désactivé tant que vous ne l'activez pas.").font(.footnote).foregroundStyle(.secondary)
                }
            }
            .disabled(envoi)
        }
        Section("Fréquence") {
            Picker("Fréquence", selection: $resume) {
                Text("Au fil de l'eau").tag(Notifications.resumeImmediat)
                Text("Un résumé par jour").tag(Notifications.resumeQuotidien)
            }
            .pickerStyle(.inline)
            .disabled(envoi)
            if Notifications.resumeSansEffet(nouveau) {
                Text("Sans e-mail ni notification sur le téléphone, le résumé ne sera pas reçu.").foregroundStyle(.red)
            }
        }
        Section {
            TextField("De (22:00)", text: $debut).keyboardType(.numbersAndPunctuation).disabled(envoi)
            TextField("À (07:00)", text: $fin).keyboardType(.numbersAndPunctuation).disabled(envoi)
            if let e = erreurCalme { Text(e).foregroundStyle(.red) }
        } header: { Text("Heures calmes") } footer: { Text("Aucune notification pendant ces heures. Laissez vide pour les désactiver.") }
        Section {
            if let e = erreur { MessageErreur(texte: e) }
            if enregistre { Text("Réglages enregistrés.").font(.headline).accessibilityAddTraits(.updatesFrequently) }
            Button("Enregistrer") { Task { await enregistrer() } }
                .disabled(envoi || erreurCalme != nil || nouveau == base)
        }
    }

    @MainActor
    private func enregistrer() async {
        let p = nouveau
        envoi = true
        erreur = nil
        defer { envoi = false }
        do {
            _ = try await modele.cles.executer(Notifications.intention(p)) { (k: String) async throws -> PreferencesNotif in
                try await modele.client!.definirPreferencesNotif(p, cle: k)
            }
            base = p
            enregistre = true
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch ErreurApi.horsLigne {
            erreur = Notifications.messageCoupure
        } catch {
            erreur = error.localizedDescription
        }
    }
}
#endif
