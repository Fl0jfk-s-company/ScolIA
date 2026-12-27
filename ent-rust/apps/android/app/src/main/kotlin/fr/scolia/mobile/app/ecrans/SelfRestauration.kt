package fr.scolia.mobile.app.ecrans

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import com.journeyapps.barcodescanner.ScanContract
import com.journeyapps.barcodescanner.ScanOptions
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.GesteSelf
import fr.scolia.mobile.core.ListeSelf
import fr.scolia.mobile.core.SelfRestauration
import fr.scolia.mobile.core.VerdictSelf
import fr.scolia.mobile.core.envoyerGestesSelf
import fr.scolia.mobile.core.listeSelf
import kotlinx.coroutines.launch
import kotlinx.serialization.json.Json
import java.time.Instant
import java.time.LocalDate
import java.time.LocalTime
import java.time.ZoneId

/** Déclaration de l'écran « Self » (une ligne dans [RegistreEcrans]). */
val ecranSelf = EcranDeclare(SelfRestauration.MODULE_SELF) { m, _, _ -> EcranSelf(m) }

// Self (socle 40, R10) : on scanne le QR ou la carte, l'appli dit ce que la liste du jour indique, garde le passage avec
// son heure et l'envoie ; la réponse du serveur remplace l'indication. Sans réseau, la liste chiffrée suffit pour servir.

private val json = Json { ignoreUnknownKeys = true }
private val PARIS: ZoneId = ZoneId.of("Europe/Paris")

private fun lire(modele: AppModele): ListeSelf? =
    modele.listeSelfGardee()?.let { runCatching { json.decodeFromString(ListeSelf.serializer(), it) }.getOrNull() }
        ?.takeIf { it.jour.take(10) == LocalDate.now(PARIS).toString() }

@Composable
fun EcranSelf(modele: AppModele) {
    val portee = rememberCoroutineScope()
    var liste by remember { mutableStateOf<ListeSelf?>(null) }
    var kind by remember { mutableStateOf("midi") }
    var verdict by remember { mutableStateOf<Pair<String, VerdictSelf>?>(null) }
    var message by remember { mutableStateOf<String?>(null) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var envoi by remember { mutableStateOf(false) }
    var saisie by remember { mutableStateOf("") }
    var version by remember { mutableIntStateOf(0) }

    suspend fun envoyer() {
        if (envoi) return
        envoi = true
        try {
            var r = modele.client!!.envoyerGestesSelf(modele.journalSelf)
            // Un passage scanné pendant l'envoi part dans la foulée.
            while (r.restants > 0 && r.envoyes + r.refuses > 0) r = modele.client!!.envoyerGestesSelf(modele.journalSelf)
            val dernier = r.derniers.lastOrNull()
            message = when {
                r.restants > 0 -> "Sans réseau : ${r.restants} passage(s) gardé(s) sur le téléphone."
                r.refuses > 0 -> "Refusé par le serveur : ${r.motif.orEmpty()}"
                dernier == null -> null
                else -> (if (dernier.enregistre) "Passage enregistré" else "Passage non enregistré") +
                    (if (dernier.verte) " (vert)." else " (orange) : ${dernier.raisons.joinToString(", ")}")
            }
        } catch (e: ErreurApi.NonAuthentifie) {
            modele.sessionPerdue()
        } catch (e: ErreurApi.AppliTropAncienne) {
            MiseAJour.exiger(e.message)
        } finally {
            modele.enregistrerJournalSelf()
            envoi = false
            version++
        }
    }

    suspend fun telecharger() {
        erreur = null
        try {
            val l = modele.client!!.listeSelf()
            modele.garderListeSelf(json.encodeToString(ListeSelf.serializer(), l), Instant.parse(l.expireLe).toEpochMilli())
            liste = l
            kind = SelfRestauration.serviceParDefaut(l, LocalTime.now(PARIS).hour)
        } catch (e: ErreurApi.NonAuthentifie) {
            modele.sessionPerdue()
        } catch (e: ErreurApi.AppliTropAncienne) {
            MiseAJour.exiger(e.message)
        } catch (e: ErreurApi.Interdit) {
            // L'établissement ne permet pas (ou plus) la liste sur les téléphones.
            modele.effacerListeSelf()
            liste = null
            erreur = e.message
        } catch (e: ErreurApi.Refus) {
            modele.effacerListeSelf()
            liste = null
            erreur = e.message
        } catch (e: ErreurApi) {
            erreur = if (liste == null) "Sans réseau et sans liste du jour : ${e.message}" else "Sans réseau : liste déjà sur le téléphone."
        }
    }

    fun passer(badge: String?, eleveId: String?) {
        val l = liste
        val eleve = if (l == null) null else if (badge != null) SelfRestauration.trouver(l, badge) else l.eleves.firstOrNull { it.eleveId == eleveId }
        verdict = if (l == null) {
            "Passage gardé" to VerdictSelf(false, "Pas de liste du jour", "Le serveur vérifiera à l'envoi.")
        } else {
            SelfRestauration.nom(eleve) to SelfRestauration.verdict(l, eleve, kind, modele.journalSelf.enAttente())
        }
        message = null
        modele.journalSelf.noter(GesteSelf(java.util.UUID.randomUUID().toString(), kind, Instant.now().toString(), badge, eleveId))
        modele.enregistrerJournalSelf()
        version++
        saisie = ""
        portee.launch { envoyer() }
    }

    val scanner = rememberLauncherForActivityResult(ScanContract()) { r -> r.contents?.let { passer(it, null) } }

    LaunchedEffect(Unit) {
        modele.relireJournalSelf()
        if (modele.journalSelf.purgerAnciens(Instant.now()) > 0) {
            modele.enregistrerJournalSelf()
            erreur = "Des passages de plus de 48 heures ont été écartés : à saisir sur le web."
        }
        liste = lire(modele)
        kind = SelfRestauration.serviceParDefaut(liste, LocalTime.now(PARIS).hour)
        telecharger()
        envoyer()
    }

    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Self")
        liste?.services?.forEach { s ->
            FilterChip(selected = kind == s.kind, onClick = { kind = s.kind; verdict = null }, label = { Text(s.libelle) })
        }
        Button(
            modifier = Modifier.fillMaxWidth().heightIn(min = 56.dp).testTag("self-scanner"),
            onClick = {
                scanner.launch(
                    ScanOptions().setDesiredBarcodeFormats(ScanOptions.QR_CODE, ScanOptions.CODE_39)
                        .setPrompt("Visez le QR ou la carte de l'élève").setBeepEnabled(false),
                )
            },
        ) { Text("Scanner") }
        MessageErreur(erreur)
        verdict?.let { (nom, v) ->
            Text(nom, style = MaterialTheme.typography.headlineSmall, modifier = Modifier.testTag("self-nom"))
            Text(
                (if (v.vert) "VERT · " else "ORANGE · ") + v.titre,
                color = if (v.vert) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.error,
                style = MaterialTheme.typography.titleLarge,
                modifier = Modifier.testTag("self-verdict"),
            )
            Text(v.message)
            v.consignes.forEach { Text("⚠ $it", color = MaterialTheme.colorScheme.error) }
        }
        message?.let { Text(it, Modifier.testTag("self-message")) }
        val attente = remember(version) { modele.journalSelf.enAttente().size }
        if (attente > 0) {
            Text("$attente passage(s) non envoyé(s).", Modifier.testTag("self-attente"))
            OutlinedButton(enabled = !envoi, onClick = { portee.launch { envoyer() } }, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp)) {
                Text("Envoyer maintenant")
            }
        }
        HorizontalDivider()
        val l = liste
        if (l != null) {
            OutlinedTextField(saisie, { saisie = it }, label = { Text("Sans carte : nom de l'élève") }, modifier = Modifier.fillMaxWidth())
            SelfRestauration.chercher(l, saisie).forEach { e ->
                OutlinedButton(onClick = { passer(null, e.eleveId) }, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp)) {
                    Text("${SelfRestauration.nom(e)} ${e.classe.orEmpty()}")
                }
            }
            Ligne("Liste du jour", "${l.eleves.size} élève(s), effacée à la fin du jour")
        }
        OutlinedButton(onClick = { portee.launch { telecharger() } }, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp)) {
            Text("Mettre à jour la liste")
        }
    }
}
