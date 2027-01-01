package fr.scolia.mobile.app.ecrans

import android.content.Context
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Checkbox
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import com.google.zxing.BarcodeFormat
import com.journeyapps.barcodescanner.BarcodeEncoder
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.AllergenesMenu
import fr.scolia.mobile.core.ChoisirPlatBody
import fr.scolia.mobile.core.ChoixDuJour
import fr.scolia.mobile.core.choisirPlatRepas
import fr.scolia.mobile.core.choixRepas
import fr.scolia.mobile.core.DemandeJoursBody
import fr.scolia.mobile.core.JoursRepasEleve
import fr.scolia.mobile.core.demanderJoursRepas
import fr.scolia.mobile.core.joursRepas
import fr.scolia.mobile.core.MenuCantine
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.EtatConnexion
import fr.scolia.mobile.core.JourRepas
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.Profil
import fr.scolia.mobile.core.QrRepas
import fr.scolia.mobile.core.SelfRestauration
import fr.scolia.mobile.core.qrRepas
import fr.scolia.mobile.core.ReserverRepasBody
import fr.scolia.mobile.core.Restauration
import fr.scolia.mobile.core.allergenesMenus
import fr.scolia.mobile.core.annulerDispenseRepas
import fr.scolia.mobile.core.annulerReservationRepas
import fr.scolia.mobile.core.calendrierRepas
import fr.scolia.mobile.core.menusCantine
import fr.scolia.mobile.core.poserDispenseRepas
import fr.scolia.mobile.core.reserverRepas
import kotlinx.coroutines.launch
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.Json
import java.time.LocalDate
import java.time.ZoneId

/** Déclaration de l'écran « Repas » (une ligne dans [RegistreEcrans]). */
val ecranRepas = EcranDeclare(fr.scolia.mobile.core.Restauration.MODULE) { m, c, _ -> EcranRepas(m, c) }

// Restauration (socle 40) : menus publiés de la semaine, puis droit au repas de l'élève ou de l'enfant (R1) et dispenses
// (R0). Le serveur décide de tout : heure limite, horizon, droit. Allergènes : les 14 du menu, « non renseigné » jamais lu
// « sans allergène » ; le filtre personnel reste sur l'appareil. Le droit et les dispenses ne passent pas par le cache hors ligne.

private fun aujourdhui(): LocalDate = LocalDate.now(ZoneId.of("Europe/Paris"))

private fun <T> directRepas(v: T): Lecture<T> = Lecture(v, false, System.currentTimeMillis())

@Composable
fun EcranRepas(modele: AppModele, c: EtatConnexion.Connecte) {
    var lundi by remember { mutableStateOf(Restauration.lundi(aujourdhui())) }
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            OutlinedButton(onClick = { lundi = lundi.minusWeeks(1) }, modifier = Modifier.heightIn(min = 48.dp).testTag("semaine-precedente")) { Text("Semaine précédente") }
            OutlinedButton(onClick = { lundi = lundi.plusWeeks(1) }, modifier = Modifier.heightIn(min = 48.dp).testTag("semaine-suivante")) { Text("Semaine suivante") }
        }
        if (c.espace.profil == Profil.ELEVE) MonQrRepas(modele)
        MenusDeLaSemaine(modele, lundi)
        Titre("Mes repas")
        when (c.espace.profil) {
            Profil.ELEVE -> c.me.eleveId?.let { DroitDe(modele, it, lundi) } ?: Text("Compte élève non lié.")
            Profil.FAMILLE -> AvecEnfants(modele) { e -> DroitDe(modele, e.id, lundi) }
            else -> Text("Information non disponible.")
        }
    }
}

/**
 * QR du jour de l'élève (socle 40, R10), à présenter au self. Gardé chiffré quelques jours : il s'affiche sans réseau.
 * L'écran interdit les captures (FLAG_SECURE) et le code ne vaut que le jour même.
 */
@Composable
private fun MonQrRepas(modele: AppModele) {
    val codec = remember { Json { ignoreUnknownKeys = true } }
    var liste by remember { mutableStateOf<List<QrRepas>>(emptyList()) }
    var ouvert by remember { mutableStateOf(false) }
    val serialiseur = remember { ListSerializer(QrRepas.serializer()) }
    LaunchedEffect(Unit) {
        modele.qrRepasGardes()?.let { t -> runCatching { codec.decodeFromString(serialiseur, t) }.onSuccess { liste = it } }
        try {
            liste = modele.client!!.qrRepas()
            modele.garderQrRepas(codec.encodeToString(serialiseur, liste))
        } catch (e: ErreurApi.NonAuthentifie) {
            modele.sessionPerdue()
        } catch (e: ErreurApi.AppliTropAncienne) {
            MiseAJour.exiger(e.message)
        } catch (e: ErreurApi) {
            // Sans réseau : les codes déjà gardés restent utilisables.
        }
    }
    val qr = SelfRestauration.qrDuJour(liste, aujourdhui().toString()) ?: return
    OutlinedButton(onClick = { ouvert = !ouvert }, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("mon-qr-repas")) {
        Text(if (ouvert) "Masquer mon QR du self" else "Mon QR du self")
    }
    if (ouvert) {
        val image = remember(qr.charge) { BarcodeEncoder().encodeBitmap(qr.charge, BarcodeFormat.QR_CODE, 640, 640).asImageBitmap() }
        Image(image, contentDescription = "Mon QR pour le self", modifier = Modifier.fillMaxWidth(), contentScale = ContentScale.FillWidth)
        Text("Valable aujourd'hui seulement.", style = MaterialTheme.typography.bodySmall)
    }
}

private const val PREFS_FILTRE = "scolia_filtre_allergenes"
private const val CLE_FILTRE = "filtre"

private data class DonneesMenus(val menus: List<MenuCantine>, val allergenes: List<AllergenesMenu>)

/**
 * Menus de la semaine avec leurs allergènes. Le filtre personnel (« signaler les plats contenant du lait ») est gardé
 * **sur cet appareil seulement** (R-RS17) : il n'est jamais envoyé au serveur.
 */
@Composable
private fun MenusDeLaSemaine(modele: AppModele, lundi: LocalDate) {
    val client = modele.client!!
    val vendredi = lundi.plusDays(4)
    val contexte = LocalContext.current
    val prefs = remember { contexte.getSharedPreferences(PREFS_FILTRE, Context.MODE_PRIVATE) }
    var filtre by remember { mutableStateOf(Restauration.filtreDepuisTexte(prefs.getString(CLE_FILTRE, null))) }
    var ouvert by remember { mutableStateOf(false) }
    Chargeur("menus-$lundi", modele::sessionPerdue, {
        directRepas(
            try {
                DonneesMenus(
                    client.menusCantine(lundi.toString(), vendredi.toString()),
                    try { client.allergenesMenus(lundi.toString(), vendredi.toString()) } catch (e: ErreurApi.Interdit) { emptyList() } catch (e: ErreurApi.Introuvable) { emptyList() },
                )
            } catch (e: ErreurApi.Interdit) {
                DonneesMenus(emptyList(), emptyList())
            },
        )
    }) { d, _ ->
        Titre("Menus du ${Restauration.libelleJour(lundi)} au ${Restauration.libelleJour(vendredi)}")
        OutlinedButton(onClick = { ouvert = !ouvert }, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("filtre-allergenes")) {
            Text(if (filtre.isEmpty()) "Signaler des allergènes" else "Allergènes signalés : ${filtre.size}")
        }
        if (ouvert) {
            Text("Ce choix reste sur ce téléphone : l'établissement ne le sait pas.", style = MaterialTheme.typography.bodySmall)
            Restauration.ALLERGENES.forEach { a ->
                val actif = a in filtre
                val modif = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("filtre-$a")
                val bascule = {
                    filtre = if (actif) filtre - a else filtre + a
                    prefs.edit().putString(CLE_FILTRE, Restauration.filtreVersTexte(filtre)).apply()
                }
                if (actif) Button(onClick = { bascule() }, modifier = modif) { Text("✓ ${Restauration.libelleAllergene(a)}") }
                else OutlinedButton(onClick = { bascule() }, modifier = modif) { Text(Restauration.libelleAllergene(a)) }
            }
        }
        Restauration.joursOuvres(lundi).forEach { j ->
            val m = Restauration.menuDuJour(d.menus, j)
            if (m == null) {
                Ligne(Restauration.libelleJour(j), "Menu non publié")
            } else {
                Ligne(Restauration.libelleJour(j), Restauration.lignes(m).joinToString(" · ") { it.second }.ifBlank { "Menu non publié" })
                if (m.notes.isNotBlank()) Text(m.notes, style = MaterialTheme.typography.bodySmall)
                val al = Restauration.allergenesDuJour(d.allergenes, j)
                if (al == null) {
                    Text("Allergènes non renseignés", style = MaterialTheme.typography.bodySmall)
                } else {
                    val signales = Restauration.lignesASignaler(al, filtre).map { it.ligne }.toSet()
                    al.lignes.forEach { l ->
                        val texte = "${Restauration.libelleLigne(l.ligne)} : ${Restauration.texteAllergenes(l)}"
                        if (l.ligne in signales) Text("⚠ $texte", color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodySmall)
                        else Text(texte, style = MaterialTheme.typography.bodySmall)
                    }
                }
            }
            HorizontalDivider()
        }
    }
}

@Composable
private fun DroitDe(modele: AppModele, eleveId: String, lundi: LocalDate) {
    val client = modele.client!!
    var version by remember { mutableIntStateOf(0) }
    var message by remember { mutableStateOf<String?>(null) }
    Chargeur("droit-$eleveId-$lundi-$version", modele::sessionPerdue, {
        directRepas(
            try {
                val du = lundi.toString()
                val au = lundi.plusDays(4).toString()
                val calendrier = client.calendrierRepas(eleveId, du, au)
                val choix = try { client.choixRepas(eleveId, du, au) } catch (e: ErreurApi.Interdit) { emptyList() } catch (e: ErreurApi.Introuvable) { emptyList() }
                calendrier to choix
            } catch (e: ErreurApi.Interdit) {
                emptyList<JourRepas>() to emptyList<ChoixDuJour>()
            },
        )
    }) { (lignes, choix), _ ->
        message?.let { Text(it, color = MaterialTheme.colorScheme.error) }
        if (lignes.isEmpty()) Text("Ni repas compté ni réservation possible cette semaine.")
        lignes.forEach { l ->
            val jour = LocalDate.parse(l.jour.take(10))
            val etat = if (l.reservationId != null) "Réservé" else if (l.statut == "rien") "Non réservé" else Restauration.libelleStatut(l.statut)
            Ligne("${Restauration.libelleJour(jour)} · ${l.service}", l.explication.ifBlank { etat }, etat)
            l.limite?.let { Text(Restauration.libelleLimite(it), style = MaterialTheme.typography.bodySmall) }
            val fin: (String?) -> Unit = { message = it; version++ }
            if (l.peutReserver) Reserver(modele, eleveId, l, fin)
            val reservation = l.reservationId
            if (reservation != null && l.peutAnnulerReservation) {
                Geste("Annuler la réservation", "annule-reservation-$reservation", modele, fin) {
                    modele.cles.executer(Restauration.intentionAnnulationReservation(eleveId, reservation)) { k -> modele.client!!.annulerReservationRepas(eleveId, reservation, k) }
                    null
                }
            }
            Restauration.choixDe(choix, l.activiteId, l.jour)?.let { ChoisirPlat(modele, eleveId, it, fin) }
            if (l.peutPrevenir) PoserDispense(modele, eleveId, l.activiteId, l.jour, l.service, fin)
            val dispense = l.dispenseId
            if (dispense != null && l.peutReprendre) {
                Geste("Finalement, mangera", "annule-$dispense", modele, fin) {
                    modele.cles.executer(Restauration.intentionAnnulation(eleveId, dispense)) { k -> modele.client!!.annulerDispenseRepas(eleveId, dispense, k) }
                    null
                }
            }
            HorizontalDivider()
        }
        Text("L'heure limite et les règles sont celles de l'établissement : le serveur confirme chaque demande.", style = MaterialTheme.typography.bodySmall)
    }
    JoursHabituels(modele, eleveId)
    PreferencesEtRemises(modele, eleveId, lundi)
}

private val JOURS_COURTS = listOf("Lun", "Mar", "Mer", "Jeu", "Ven", "Sam", "Dim")

private fun resumeJours(j: List<Boolean>): String =
    JOURS_COURTS.filterIndexed { i, _ -> j.getOrElse(i) { false } }.joinToString(", ").ifBlank { "aucun jour" }

/** RES-122 : les jours habituels, et la demande d'en changer à partir de lundi prochain (la restauration décide). */
@Composable
private fun JoursHabituels(modele: AppModele, eleveId: String) {
    val client = modele.client!!
    var version by remember(eleveId) { mutableIntStateOf(0) }
    var message by remember(eleveId) { mutableStateOf<String?>(null) }
    Chargeur("jours-$eleveId-$version", modele::sessionPerdue, {
        directRepas(
            try {
                client.joursRepas(eleveId)
            } catch (e: ErreurApi.Interdit) {
                emptyList<JoursRepasEleve>()
            },
        )
    }) { services, _ ->
        message?.let { Text(it) }
        services.forEach { s ->
            var choix by remember(s.activiteId, version) { mutableStateOf(s.jours) }
            Text("${s.service} : ${resumeJours(s.jours)}", style = MaterialTheme.typography.titleSmall)
            s.demande?.let { Text("Demande en attente : ${resumeJours(it.jours)}.", style = MaterialTheme.typography.bodySmall) }
            JOURS_COURTS.forEachIndexed { i, nom ->
                if (s.ouverts.getOrElse(i) { false }) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Checkbox(
                            choix.getOrElse(i) { false },
                            { coche -> choix = choix.mapIndexed { k, v -> if (k == i) coche else v } },
                            modifier = Modifier.testTag("jour-repas-${s.activiteId}-$i"),
                        )
                        Text(nom)
                    }
                }
            }
            if (choix != s.jours) {
                Geste("Demander à partir de lundi prochain", "demande-jours-${s.activiteId}", modele, { message = it ?: "Demande envoyée à la restauration."; version++ }) {
                    val corps = DemandeJoursBody(s.activiteId, choix, Restauration.lundi(aujourdhui()).plusWeeks(1).toString())
                    modele.cles.executer("jours-repas:$eleveId:${s.activiteId}:${corps.jours}:${corps.aPartirDe}") { k -> modele.client!!.demanderJoursRepas(eleveId, corps, k) }
                    null
                }
            }
            HorizontalDivider()
        }
    }
}

/** R4 : le plat du jour parmi ceux proposés. Sans choix, le plat par défaut est servi. */
@Composable
private fun ChoisirPlat(modele: AppModele, eleveId: String, c: ChoixDuJour, termine: (String?) -> Unit) {
    Text("Plat", style = MaterialTheme.typography.titleSmall)
    c.plats.forEach { p ->
        if (c.modifiable && p.id != c.choisi) {
            Geste(Restauration.libellePlat(p, c), "plat-${c.jour}-${p.id}", modele, termine) {
                val corps = ChoisirPlatBody(c.activiteId, c.jour.take(10), p.id)
                modele.cles.executer(Restauration.intentionChoix(eleveId, corps)) { k -> modele.client!!.choisirPlatRepas(eleveId, corps, k) }
                null
            }
        } else {
            Text(Restauration.libellePlat(p, c))
        }
    }
    Text(
        if (c.modifiable) Restauration.libelleLimite(c.limite) else "Le choix du plat est clos.",
        style = MaterialTheme.typography.bodySmall,
    )
}

@Composable
private fun Reserver(modele: AppModele, eleveId: String, l: JourRepas, termine: (String?) -> Unit) {
    Geste("Réserver", "reserver-${l.jour}-${l.activiteId}", modele, termine) {
        val corps = ReserverRepasBody(l.activiteId, listOf(l.jour.take(10)))
        Restauration.refusReservation(
            modele.cles.executer(Restauration.intentionReservation(eleveId, corps)) { k -> modele.client!!.reserverRepas(eleveId, corps, k) },
        )
    }
}

/** Bouton d'écriture : un seul envoi à la fois ; le message rendu (refus) est affiché au-dessus de la semaine. */
@Composable
private fun Geste(libelle: String, repere: String, modele: AppModele, termine: (String?) -> Unit, action: suspend () -> String?) {
    var envoi by remember(repere) { mutableStateOf(false) }
    val portee = rememberCoroutineScope()
    OutlinedButton(
        enabled = !envoi,
        modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag(repere),
        onClick = {
            envoi = true
            portee.launch {
                var retour: String? = null
                try {
                    retour = action()
                } catch (e: ErreurApi.NonAuthentifie) {
                    modele.sessionPerdue()
                } catch (e: ErreurApi.AppliTropAncienne) {
                    MiseAJour.exiger(e.message)
                } catch (e: kotlinx.coroutines.CancellationException) {
                    throw e
                } catch (e: Exception) {
                    retour = libelleErreur(e)
                }
                envoi = false
                termine(retour)
            }
        },
    ) { Text(libelle) }
}

private fun libelleErreur(e: Exception): String = e.message ?: "L'opération n'a pas abouti. Réessayez."

@Composable
private fun PoserDispense(modele: AppModele, eleveId: String, activiteId: String, jour: String, activite: String, termine: (String?) -> Unit) {
    var dialogue by remember(jour, activiteId) { mutableStateOf(false) }
    var cause by remember(jour, activiteId) { mutableStateOf<String?>(null) }
    var envoi by remember(jour, activiteId) { mutableStateOf(false) }
    val portee = rememberCoroutineScope()
    OutlinedButton(onClick = { dialogue = true }, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("dispense-$jour-$activiteId")) { Text("Ne mangera pas") }
    if (dialogue) {
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { if (!envoi) dialogue = false },
            title = { Text("Dispense du ${Restauration.libelleJour(LocalDate.parse(jour.take(10)))}") },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    Text(activite)
                    Restauration.CAUSES_FAMILLE.forEach { c ->
                        val modif = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("cause-$c")
                        if (c == cause) Button(onClick = {}, modifier = modif) { Text(Restauration.libelleCause(c)) }
                        else OutlinedButton(onClick = { cause = c }, modifier = modif) { Text(Restauration.libelleCause(c)) }
                    }
                    Text("Aucun texte libre : la cause est choisie dans la liste.", style = MaterialTheme.typography.bodySmall)
                }
            },
            confirmButton = {
                TextButton(
                    enabled = cause != null && !envoi,
                    onClick = {
                        val c = cause ?: return@TextButton
                        envoi = true
                        portee.launch {
                            val corps = Restauration.corpsDispense(activiteId, jour, c)
                            var retour: String? = null
                            try {
                                modele.cles.executer(Restauration.intentionDispense(eleveId, corps)) { k -> modele.client!!.poserDispenseRepas(eleveId, corps, k) }
                            } catch (e: ErreurApi.NonAuthentifie) {
                                modele.sessionPerdue()
                            } catch (e: ErreurApi.AppliTropAncienne) {
                                MiseAJour.exiger(e.message)
                            } catch (e: kotlinx.coroutines.CancellationException) {
                                throw e
                            } catch (e: Exception) {
                                retour = libelleErreur(e)
                            }
                            envoi = false
                            dialogue = false
                            termine(retour)
                        }
                    },
                ) { Text("Confirmer") }
            },
            dismissButton = { TextButton(enabled = !envoi, onClick = { dialogue = false }) { Text("Annuler") } },
        )
    }
}
