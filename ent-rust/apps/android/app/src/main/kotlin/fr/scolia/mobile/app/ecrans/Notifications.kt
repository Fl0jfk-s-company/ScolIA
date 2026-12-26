package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.MODULE_NOTIFICATIONS
import fr.scolia.mobile.core.Notifications
import fr.scolia.mobile.core.PreferencesNotif
import fr.scolia.mobile.core.LigneNotif
import fr.scolia.mobile.core.ReglagesFinsNotif
import fr.scolia.mobile.core.definirReglagesFinsNotif
import fr.scolia.mobile.core.mesReglagesFinsNotif
import fr.scolia.mobile.core.definirPreferencesNotif
import fr.scolia.mobile.core.mesEnvoisNotif
import fr.scolia.mobile.core.mesPreferencesNotif
import kotlinx.coroutines.launch

val ecranNotifications = EcranDeclare(MODULE_NOTIFICATIONS) { m, _, _ -> EcranNotifications(m) }

/**
 * Préférences de notification (socle 8) : canaux, résumé quotidien, heures calmes, et mes derniers envois. Chaque personne
 * règle les siennes ; le serveur valide. Le SMS reste désactivé tant qu'on ne l'active pas (consentement explicite).
 * Rien en cache hors ligne.
 */
@Composable
fun EcranNotifications(modele: AppModele) {
    val client = modele.client!!
    val version = 0
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Mes notifications")
        CeTelephone()
        SectionAlertesRecues(modele)
        SectionDiffusionsRecues(modele)
        SectionAvisRecus(modele)
        Chargeur(version, modele::sessionPerdue, {
            Lecture(Triple(client.mesPreferencesNotif(), client.mesReglagesFinsNotif(), client.mesEnvoisNotif()), false, System.currentTimeMillis())
        }) { (prefs, fins, envois), _ ->
            Reglages(modele, prefs)
            Sujets(modele, fins)
            Text("Mes derniers envois", style = MaterialTheme.typography.titleMedium, modifier = Modifier.padding(top = 16.dp))
            if (envois.isEmpty()) Text("Aucun envoi récent.", Modifier.testTag("envois-vide"))
            envois.take(30).forEach { e ->
                Column(Modifier.fillMaxWidth().padding(vertical = 4.dp).testTag("envoi-${e.id}")) {
                    Text(e.titre, style = MaterialTheme.typography.bodyLarge)
                    Text(Notifications.libelleEnvoi(e), color = MaterialTheme.colorScheme.onSurfaceVariant)
                }
            }
        }
    }
}

/** Notifications sur ce téléphone : rien si l'appli n'est pas configurée pour (version de test), sinon l'état et le raccourci vers le réglage Android. */
@Composable
private fun CeTelephone() {
    if (!fr.scolia.mobile.app.push.ConfigFcm.disponible()) return
    val contexte = androidx.compose.ui.platform.LocalContext.current
    val accordee = fr.scolia.mobile.app.push.Notifieur.permissionAccordee(contexte)
    Text("Sur ce téléphone", style = MaterialTheme.typography.titleMedium)
    if (accordee) {
        Text("Les notifications sont activées. Elles n'affichent jamais le détail : ouvrez ScolIA pour lire.", Modifier.testTag("push-actif"))
    } else {
        Text("Les notifications sont désactivées sur ce téléphone.", Modifier.testTag("push-inactif"))
        Button(onClick = {
            contexte.startActivity(
                android.content.Intent(android.provider.Settings.ACTION_APP_NOTIFICATION_SETTINGS)
                    .putExtra(android.provider.Settings.EXTRA_APP_PACKAGE, contexte.packageName)
                    .addFlags(android.content.Intent.FLAG_ACTIVITY_NEW_TASK),
            )
        }, Modifier.testTag("push-reglage")) { Text("Les activer") }
    }
}

@Composable
private fun Reglages(modele: AppModele, p: PreferencesNotif) {
    val client = modele.client!!
    var email by remember(p) { mutableStateOf(p.email) }
    var sms by remember(p) { mutableStateOf(p.sms) }
    var push by remember(p) { mutableStateOf(p.push) }
    var resume by remember(p) { mutableStateOf(p.resume) }
    var debut by remember(p) { mutableStateOf(p.calmeDebut?.let(Notifications::heure).orEmpty()) }
    var fin by remember(p) { mutableStateOf(p.calmeFin?.let(Notifications::heure).orEmpty()) }
    var base by remember(p) { mutableStateOf(p) }
    var tente by remember(p) { mutableStateOf(false) }
    var envoi by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var enregistre by remember { mutableStateOf(false) }
    val portee = rememberCoroutineScope()
    val erreurCalme = Notifications.erreurCalme(debut, fin)
    val nouveau = Notifications.corps(email, sms, push, resume, if (erreurCalme == null) debut else "", if (erreurCalme == null) fin else "")

    @Composable
    fun Interrupteur(titre: String, detail: String?, valeur: Boolean, tag: String, change: (Boolean) -> Unit) {
        Row(
            Modifier.fillMaxWidth().heightIn(min = 56.dp).toggleable(value = valeur, role = Role.Switch, enabled = !envoi, onValueChange = change).testTag(tag),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Column(Modifier.weight(1f)) {
                Text(titre, style = MaterialTheme.typography.bodyLarge)
                if (detail != null) Text(detail, color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
            Switch(checked = valeur, onCheckedChange = null)
        }
    }

    Text("Canaux", style = MaterialTheme.typography.titleMedium)
    Interrupteur("E-mail", null, email, "canal-email") { email = it; enregistre = false }
    Interrupteur("Notification sur le téléphone", null, push, "canal-push") { push = it; enregistre = false }
    Interrupteur("SMS", "Désactivé tant que vous ne l'activez pas.", sms, "canal-sms") { sms = it; enregistre = false }

    Text("Fréquence", style = MaterialTheme.typography.titleMedium, modifier = Modifier.padding(top = 8.dp))
    listOf(Notifications.RESUME_IMMEDIAT to "Au fil de l'eau", Notifications.RESUME_QUOTIDIEN to "Un résumé par jour (e-mail et téléphone)").forEach { (code, libelle) ->
        Row(
            Modifier.fillMaxWidth().heightIn(min = 48.dp).selectable(selected = resume == code, role = Role.RadioButton, enabled = !envoi, onClick = { resume = code; enregistre = false }).testTag("resume-$code"),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            RadioButton(selected = resume == code, onClick = null)
            Text(libelle, Modifier.padding(start = 8.dp))
        }
    }
    if (Notifications.resumeSansEffet(nouveau)) Text("Sans e-mail ni notification sur le téléphone, le résumé ne sera pas reçu.", color = MaterialTheme.colorScheme.error)

    Text("Heures calmes", style = MaterialTheme.typography.titleMedium, modifier = Modifier.padding(top = 8.dp))
    Text("Aucune notification pendant ces heures. Laissez vide pour les désactiver.", color = MaterialTheme.colorScheme.onSurfaceVariant)
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        OutlinedTextField(debut, { debut = it; enregistre = false }, label = { Text("De") }, placeholder = { Text("22:00") }, singleLine = true, enabled = !envoi, modifier = Modifier.weight(1f).testTag("calme-debut"))
        OutlinedTextField(fin, { fin = it; enregistre = false }, label = { Text("À") }, placeholder = { Text("07:00") }, singleLine = true, enabled = !envoi, modifier = Modifier.weight(1f).testTag("calme-fin"))
    }
    if (erreurCalme != null && (tente || debut.isNotBlank() || fin.isNotBlank())) Text(erreurCalme, color = MaterialTheme.colorScheme.error, modifier = Modifier.testTag("calme-erreur"))

    MessageErreur(erreur)
    if (enregistre) {
        Card(Modifier.fillMaxWidth().semantics { liveRegion = LiveRegionMode.Polite }.testTag("notif-enregistre")) {
            Text("Réglages enregistrés.", Modifier.padding(16.dp), style = MaterialTheme.typography.titleMedium)
        }
    }
    Button(
        onClick = {
            tente = true
            if (erreurCalme != null) return@Button
            envoi = true
            portee.launch {
                erreur = null
                try {
                    modele.cles.executer(Notifications.intention(nouveau)) { k -> client.definirPreferencesNotif(nouveau, k) }
                    base = nouveau
                    enregistre = true
                } catch (e: ErreurApi.NonAuthentifie) {
                    modele.sessionPerdue()
                } catch (e: ErreurApi.AppliTropAncienne) {
                    MiseAJour.exiger(e.message)
                } catch (e: kotlinx.coroutines.CancellationException) {
                    throw e
                } catch (e: ErreurApi.HorsLigne) {
                    erreur = Notifications.MESSAGE_COUPURE
                } catch (e: Exception) {
                    erreur = e.message
                } finally {
                    envoi = false
                }
            }
        },
        enabled = !envoi && nouveau != base,
        modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("notif-enregistrer"),
    ) { Text("Enregistrer") }
}

/** Réglages par sujet et heures calmes de fin de semaine. Les alertes de santé et de sécurité partent toujours. */
@Composable
private fun Sujets(modele: AppModele, depart: ReglagesFinsNotif) {
    val client = modele.client!!
    var lignes by remember(depart) { mutableStateOf(depart.lignes) }
    var debut by remember(depart) { mutableStateOf(depart.calmeWeDebut?.let(Notifications::heure).orEmpty()) }
    var fin by remember(depart) { mutableStateOf(depart.calmeWeFin?.let(Notifications::heure).orEmpty()) }
    var base by remember(depart) { mutableStateOf(depart) }
    var envoi by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }
    val portee = rememberCoroutineScope()
    val erreurCalme = Notifications.erreurCalme(debut, fin)
    val nouveau = ReglagesFinsNotif(
        calmeWeDebut = if (erreurCalme == null && debut.isNotBlank()) Notifications.minutes(debut) else null,
        calmeWeFin = if (erreurCalme == null && fin.isNotBlank()) Notifications.minutes(fin) else null,
        lignes = lignes,
    )

    fun changer(code: String, f: (LigneNotif) -> LigneNotif) {
        lignes = lignes.map { if (it.ligne == code) f(it) else it }
    }

    @Composable
    fun Choix(titre: String, valeur: Boolean, tag: String, change: (Boolean) -> Unit) {
        Row(
            Modifier.fillMaxWidth().heightIn(min = 48.dp).toggleable(value = valeur, role = Role.Switch, enabled = !envoi, onValueChange = change).testTag(tag),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Text(titre, Modifier.weight(1f))
            Switch(checked = valeur, onCheckedChange = null)
        }
    }

    Text("Selon le sujet", style = MaterialTheme.typography.titleMedium, modifier = Modifier.padding(top = 16.dp))
    Text("Les alertes de santé et de sécurité partent toujours tout de suite.", color = MaterialTheme.colorScheme.onSurfaceVariant)
    lignes.forEach { l ->
        Choix(Notifications.libelleSujet(l.ligne) + " : réglage particulier", l.personnalise, "sujet-${l.ligne}") { v -> changer(l.ligne) { it.copy(personnalise = v) } }
        if (l.personnalise) {
            Column(Modifier.padding(start = 16.dp)) {
                Choix("E-mail", l.email, "sujet-${l.ligne}-email") { v -> changer(l.ligne) { it.copy(email = v) } }
                Choix("Téléphone", l.push, "sujet-${l.ligne}-push") { v -> changer(l.ligne) { it.copy(push = v) } }
                Choix("SMS", l.sms, "sujet-${l.ligne}-sms") { v -> changer(l.ligne) { it.copy(sms = v) } }
                Choix("Résumé chaque matin", l.quotidien, "sujet-${l.ligne}-resume") { v -> changer(l.ligne) { it.copy(quotidien = v) } }
            }
        }
    }
    Text("Heures calmes le samedi et le dimanche (vide : comme en semaine)", style = MaterialTheme.typography.bodyLarge)
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        OutlinedTextField(debut, { debut = it }, label = { Text("De") }, singleLine = true, enabled = !envoi, modifier = Modifier.weight(1f).testTag("calme-we-debut"))
        OutlinedTextField(fin, { fin = it }, label = { Text("À") }, singleLine = true, enabled = !envoi, modifier = Modifier.weight(1f).testTag("calme-we-fin"))
    }
    if (erreurCalme != null) Text(erreurCalme, color = MaterialTheme.colorScheme.error)
    if (Notifications.sujetSansCanal(nouveau)) Text("Gardez au moins un canal sur chaque sujet.", color = MaterialTheme.colorScheme.error)
    MessageErreur(erreur)
    Button(
        onClick = {
            envoi = true
            portee.launch {
                erreur = null
                try {
                    base = modele.cles.executer("notif-sujets:$nouveau") { k -> client.definirReglagesFinsNotif(nouveau, k) }
                    lignes = base.lignes
                } catch (e: ErreurApi.NonAuthentifie) {
                    modele.sessionPerdue()
                } catch (e: ErreurApi.AppliTropAncienne) {
                    MiseAJour.exiger(e.message)
                } catch (e: kotlinx.coroutines.CancellationException) {
                    throw e
                } catch (e: ErreurApi.HorsLigne) {
                    erreur = Notifications.MESSAGE_COUPURE
                } catch (e: Exception) {
                    erreur = e.message
                } finally {
                    envoi = false
                }
            }
        },
        enabled = !envoi && erreurCalme == null && !Notifications.sujetSansCanal(nouveau) && nouveau != base,
        modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("sujets-enregistrer"),
    ) { Text("Enregistrer les sujets") }
}
