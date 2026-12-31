package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.Checkbox
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.LiveRegionMode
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
import fr.scolia.mobile.core.MODULE_SURVEILLANCE_EXAMEN
import fr.scolia.mobile.core.MaSurveillance
import fr.scolia.mobile.core.SurveillanceExamens
import fr.scolia.mobile.core.accuserErratum
import fr.scolia.mobile.core.appelSalleExamen
import fr.scolia.mobile.core.demanderEchange
import fr.scolia.mobile.core.echangesSurveillance
import fr.scolia.mobile.core.reprendreSurveillance
import fr.scolia.mobile.core.erratasExamen
import fr.scolia.mobile.core.mesSurveillancesExamen
import fr.scolia.mobile.core.banqueSujetsExamens
import fr.scolia.mobile.core.lienSujetBanque
import fr.scolia.mobile.core.NotesFrais
import androidx.compose.ui.platform.LocalUriHandler
import fr.scolia.mobile.core.ApiClient
import fr.scolia.mobile.core.GesteExamen
import fr.scolia.mobile.core.LigneAppelExamen
import fr.scolia.mobile.core.envoyerGestesExamen
import androidx.compose.runtime.LaunchedEffect
import kotlinx.serialization.builtins.ListSerializer
import java.time.Instant
import fr.scolia.mobile.core.rendreTempsExamen
import fr.scolia.mobile.core.signalerIncidentExamen
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch

/**
 * Surveillance d'examen (socle 38, EX16) : mes surveillances, l'appel de la salle (pointage, sortie), le signalement d'un
 * incident. Les mesures d'aménagement s'affichent par code, jamais avec leur motif. La liste et l'appel se relisent sans réseau
 * (cache chiffré du jour) ; pointages et sorties pris sans réseau restent sur le téléphone et partent au retour (EXA-421), sans
 * jamais écraser la saisie faite entre-temps par une autre personne.
 */
@Composable
fun EcranSurveillanceExamen(modele: AppModele) {
    val client = modele.client!!
    var salle by remember { mutableStateOf<MaSurveillance?>(null) }
    var version by remember { mutableIntStateOf(0) }
    var erreur by remember { mutableStateOf<String?>(null) }
    val portee = rememberCoroutineScope()
    fun agir(bloc: suspend () -> Unit) {
        portee.launch {
            try { erreur = null; bloc(); version++ } catch (x: CancellationException) { throw x }
            catch (x: ErreurApi.NonAuthentifie) { modele.sessionPerdue() }
            catch (x: ErreurApi.AppliTropAncienne) { MiseAJour.exiger(x.message) }
            catch (x: ErreurApi.HorsLigne) { erreur = "Pas de réseau : le geste n'est pas parti." }
            catch (x: Exception) { erreur = x.message }
        }
    }
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Surveillance d'examen")
        val choisie = salle
        if (choisie == null) {
            MessageErreur(erreur)
            Chargeur("surveillances-$version", modele::sessionPerdue, {
                // Les errata sont lus avec la liste : un erratum non lu se voit avant d'ouvrir la salle. Leur échec ne bloque pas la liste.
                val errata = runCatching { client.erratasExamen() }.getOrDefault(emptyList())
                val lu = modele.lecteur?.lire("/examens/mes-surveillances", ListSerializer(MaSurveillance.serializer()))
                    ?: Lecture(client.mesSurveillancesExamen(), false, System.currentTimeMillis())
                Lecture(SurveillanceExamens.ordonner(lu.valeur) to errata, lu.horsLigne, lu.horodatageMs)
            }) { (l, errata), _ ->
                if (l.isEmpty()) Text("Aucune surveillance à venir.", Modifier.testTag("exa-aucune"))
                l.forEach { s ->
                    Card(Modifier.fillMaxWidth().testTag("exa-surv-${s.id}")) {
                        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                            Text(SurveillanceExamens.titre(s), style = MaterialTheme.typography.titleMedium)
                            Text(SurveillanceExamens.detail(s), color = MaterialTheme.colorScheme.onSurfaceVariant)
                            val nonLus = SurveillanceExamens.nbNonLus(errata, s.epreuveId)
                            if (nonLus > 0) Text(SurveillanceExamens.libelleNonLus(nonLus), color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.titleSmall, modifier = Modifier.testTag("exa-errata-badge-${s.id}"))
                            Button(onClick = { salle = s }, Modifier.heightIn(min = 48.dp).testTag("exa-ouvrir-${s.id}")) { Text("Ouvrir la salle") }
                            if (s.echangeDemande) Text("Proposée à la reprise à vos collègues.", color = MaterialTheme.colorScheme.onSurfaceVariant)
                            OutlinedButton(
                                onClick = { agir { modele.cles.executer(SurveillanceExamens.intentionEchange(s.id, !s.echangeDemande)) { k -> client.demanderEchange(s.id, !s.echangeDemande, k) } } },
                                Modifier.heightIn(min = 48.dp).testTag("exa-echange-${s.id}"),
                            ) { Text(if (s.echangeDemande) "Retirer ma proposition" else "Chercher un remplaçant") }
                        }
                    }
                }
            }
            Chargeur("echanges-$version", modele::sessionPerdue, {
                Lecture(client.echangesSurveillance(), false, System.currentTimeMillis())
            }) { l, _ ->
                if (l.isNotEmpty()) Titre("Surveillances à reprendre")
                l.forEach { e ->
                    Card(Modifier.fillMaxWidth().testTag("exa-reprendre-${e.surveillanceId}")) {
                        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                            Text(SurveillanceExamens.titreEchange(e), style = MaterialTheme.typography.titleMedium)
                            Text(SurveillanceExamens.detailEchange(e), color = MaterialTheme.colorScheme.onSurfaceVariant)
                            Button(
                                onClick = { agir { modele.cles.executer(SurveillanceExamens.intentionReprise(e.surveillanceId)) { k -> client.reprendreSurveillance(e.surveillanceId, k) } } },
                                Modifier.heightIn(min = 48.dp).testTag("exa-je-prends-${e.surveillanceId}"),
                            ) { Text("Je la prends") }
                        }
                    }
                }
            }
            // La banque n'est ouverte qu'aux professeurs, à la direction et à la gestion : un refus la laisse simplement absente.
            val liens = LocalUriHandler.current
            Chargeur("banque-sujets", modele::sessionPerdue, {
                Lecture(runCatching { client.banqueSujetsExamens() }.getOrDefault(emptyList()), false, System.currentTimeMillis())
            }) { l, _ ->
                if (l.isNotEmpty()) Titre("Banque de sujets")
                l.forEach { b ->
                    Card(Modifier.fillMaxWidth().testTag("exa-banque-${b.sujetId}")) {
                        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                            Text("${b.epreuve} · ${b.variante}", style = MaterialTheme.typography.titleMedium)
                            Text(listOfNotNull(b.matiere, b.session).joinToString(" · "), color = MaterialTheme.colorScheme.onSurfaceVariant)
                            Button(
                                onClick = { agir { val lien = client.lienSujetBanque(b.sujetId, java.util.UUID.randomUUID().toString()); liens.openUri(NotesFrais.adresseAbsolue(client.baseUrl, lien.url)) } },
                                Modifier.heightIn(min = 48.dp),
                            ) { Text("Télécharger (journalisé)") }
                        }
                    }
                }
            }
        } else {
            OutlinedButton(onClick = { salle = null }, Modifier.heightIn(min = 48.dp).testTag("exa-retour")) { Text("Mes surveillances") }
            SalleExamen(modele, choisie)
        }
    }
}

@Composable
private fun SalleExamen(modele: AppModele, s: MaSurveillance) {
    val client = modele.client!!
    var version by remember { mutableIntStateOf(0) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var resultat by remember { mutableStateOf<String?>(null) }
    var nature by remember { mutableStateOf("malaise") }
    var description by remember { mutableStateOf("") }
    var tente by remember { mutableStateOf(false) }
    var copie by remember { mutableStateOf(true) }
    val portee = rememberCoroutineScope()

    fun gerer(e: Exception) {
        when (e) {
            is ErreurApi.NonAuthentifie -> modele.sessionPerdue()
            is ErreurApi.AppliTropAncienne -> MiseAJour.exiger(e.message)
            is ErreurApi.HorsLigne -> erreur = "Pas de réseau : le geste n'est pas parti. Réessaie, il ne sera pas enregistré deux fois."
            else -> erreur = e.message
        }
    }

    fun agir(message: String, bloc: suspend () -> Unit) {
        portee.launch {
            try { erreur = null; bloc(); resultat = message; version++ } catch (x: CancellationException) { throw x } catch (x: Exception) { gerer(x) }
        }
    }

    Text(SurveillanceExamens.titre(s), style = MaterialTheme.typography.titleLarge)
    val r = resultat
    if (r != null) {
        Card(Modifier.fillMaxWidth().semantics { liveRegion = LiveRegionMode.Polite }.testTag("exa-resultat")) {
            Text(r, Modifier.padding(16.dp), style = MaterialTheme.typography.titleMedium)
        }
    }
    MessageErreur(erreur)

    Chargeur("errata-${s.epreuveId}-$version", modele::sessionPerdue, {
        Lecture(SurveillanceExamens.erratasEpreuve(client.erratasExamen(), s.epreuveId), false, System.currentTimeMillis())
    }) { errata, _ ->
        if (errata.isNotEmpty()) {
            Titre("Errata du sujet")
            errata.forEach { e ->
                Card(Modifier.fillMaxWidth().testTag("exa-erratum-${e.id}")) {
                    Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                        Text(SurveillanceExamens.titreErratum(e), style = MaterialTheme.typography.titleMedium)
                        Text(e.texte)
                        Text(SurveillanceExamens.dateHeure(e.publieLe), color = MaterialTheme.colorScheme.onSurfaceVariant)
                        if (e.lu) Text("Lu", color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.testTag("exa-erratum-lu-${e.id}"))
                        else Button(
                            onClick = { agir("Erratum n° ${e.numero} : lecture enregistrée.") { modele.cles.executer(SurveillanceExamens.intentionErratumLu(e.id)) { k -> client.accuserErratum(e.id, k) } } },
                            Modifier.heightIn(min = 48.dp).testTag("exa-erratum-lire-${e.id}"),
                        ) { Text("J'ai lu, à annoncer en salle") }
                    }
                }
            }
        }
    }

    Titre("Appel")
    var attente by remember { mutableIntStateOf(0) }
    suspend fun envoyer(): String? {
        val r = client.envoyerGestesExamen(modele.journalExamen, modele.cles)
        modele.enregistrerJournalExamen()
        attente = r.restants
        return r.motif?.let { "Pointage refusé. $it" }
    }
    fun pointer(g: GesteExamen, message: String) {
        modele.journalExamen.noter(g)
        modele.enregistrerJournalExamen()
        portee.launch {
            try {
                erreur = null
                erreur = envoyer()
                resultat = if (attente > 0) "Sans réseau : gardé sur le téléphone." else message
                version++
            } catch (x: CancellationException) { throw x } catch (x: Exception) { gerer(x) }
        }
    }
    LaunchedEffect(s.salleEpreuveId) {
        modele.relireJournalExamen()
        attente = modele.journalExamen.enAttente().size
        if (attente > 0) try { erreur = envoyer(); version++ } catch (x: CancellationException) { throw x } catch (x: Exception) { gerer(x) }
    }
    if (attente > 0) {
        Text("$attente geste(s) gardé(s) sur le téléphone, pas encore envoyé(s).", Modifier.testTag("exa-attente"))
        OutlinedButton(onClick = { portee.launch { try { erreur = envoyer(); version++ } catch (x: CancellationException) { throw x } catch (x: Exception) { gerer(x) } } },
            Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("exa-envoyer")) { Text("Envoyer maintenant") }
    }
    Chargeur("appel-${s.salleEpreuveId}-$version", modele::sessionPerdue, {
        val chemin = "/examens/salles/${ApiClient.seg(s.salleEpreuveId)}/appel"
        val lu = modele.lecteur?.lire(chemin, ListSerializer(LigneAppelExamen.serializer()))
            ?: Lecture(client.appelSalleExamen(s.salleEpreuveId), false, System.currentTimeMillis())
        Lecture(SurveillanceExamens.ordonnerAppel(SurveillanceExamens.appliquer(lu.valeur, modele.journalExamen.enAttente())), lu.horsLigne, lu.horodatageMs)
    }) { l, _ ->
        Text(SurveillanceExamens.resume(l), Modifier.testTag("exa-resume"))
        Row(verticalAlignment = Alignment.CenterVertically) {
            Checkbox(copie, { copie = it }, Modifier.testTag("exa-copie"))
            Text("La copie est rendue à la sortie")
        }
        l.forEach { c ->
            Column(Modifier.testTag("exa-cand-${c.candidatId}"), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                Text("Table ${c.numeroTable} · ${SurveillanceExamens.nomComplet(c)}", style = MaterialTheme.typography.titleMedium)
                Text(SurveillanceExamens.libelleStatut(c.statut), color = MaterialTheme.colorScheme.onSurfaceVariant)
                if (c.retardHorsDelai) {
                    Text("Arrivé après le retard admis : prévenez la direction.", Modifier.testTag("exa-hors-delai-${c.candidatId}"))
                }
                if (c.mesures.isNotEmpty()) {
                    Text("À appliquer : " + c.mesures.joinToString(", ") { SurveillanceExamens.libelleMesure(it) }, Modifier.testTag("exa-mesures-${c.candidatId}"))
                }
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    SurveillanceExamens.STATUTS.forEach { (code, libelle) ->
                        FilterChip(
                            selected = c.statut == code,
                            onClick = { pointer(GesteExamen(s.salleEpreuveId, c.candidatId, code, le = Instant.now().toString()), "${SurveillanceExamens.nomComplet(c)} : ${libelle.lowercase()}.") },
                            label = { Text(libelle) },
                            modifier = Modifier.heightIn(min = 48.dp).testTag("exa-statut-${c.candidatId}-$code"),
                        )
                    }
                }
                if (SurveillanceExamens.peutSortir(c)) {
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        Button(onClick = { pointer(GesteExamen(s.salleEpreuveId, c.candidatId, copie = copie, le = Instant.now().toString()), "${SurveillanceExamens.nomComplet(c)} est sorti(e).") }, Modifier.heightIn(min = 48.dp).testTag("exa-sortie-${c.candidatId}")) { Text("Sortie") }
                        OutlinedButton(onClick = { pointer(GesteExamen(s.salleEpreuveId, c.candidatId, copie = copie, abandon = true, le = Instant.now().toString()), "Abandon de ${SurveillanceExamens.nomComplet(c)} enregistré.") }, Modifier.heightIn(min = 48.dp).testTag("exa-abandon-${c.candidatId}")) { Text("Abandon") }
                    }
                }
            }
            HorizontalDivider()
        }
    }

    Titre("Interruption de l'épreuve")
    var minutes by remember { mutableStateOf("") }
    var motifTemps by remember { mutableStateOf("") }
    OutlinedTextField(minutes, { minutes = it }, label = { Text("Minutes à rendre") }, modifier = Modifier.fillMaxWidth().testTag("exa-temps-minutes"))
    OutlinedTextField(motifTemps, { motifTemps = it }, label = { Text("Motif") }, modifier = Modifier.fillMaxWidth().testTag("exa-temps-motif"))
    val temps = SurveillanceExamens.corpsTemps(minutes, motifTemps)
    OutlinedButton(
        onClick = {
            if (temps != null) agir("${temps.minutes} min rendues.") { modele.cles.executer(SurveillanceExamens.intentionTemps(s.salleEpreuveId, temps)) { k -> client.rendreTempsExamen(s.salleEpreuveId, temps, k) }; minutes = ""; motifTemps = "" }
        },
        Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("exa-temps-envoyer"),
        enabled = temps != null,
    ) { Text("Rendre le temps perdu") }

    Titre("Signaler un incident")
    SurveillanceExamens.NATURES_INCIDENT.forEach { (code, libelle) ->
        FilterChip(selected = nature == code, onClick = { nature = code }, label = { Text(libelle) }, modifier = Modifier.heightIn(min = 48.dp).testTag("exa-nature-$code"))
    }
    val e = SurveillanceExamens.erreurIncident(description)
    OutlinedTextField(
        description, { description = it }, label = { Text("Ce qui s'est passé") },
        isError = tente && e != null, supportingText = { if (tente && e != null) Text(e) },
        minLines = 3, modifier = Modifier.fillMaxWidth().testTag("exa-description"),
    )
    Button(
        onClick = {
            tente = true
            if (e == null) {
                val corps = SurveillanceExamens.corpsIncident(s.salleEpreuveId, nature, description)
                agir("Incident signalé.") { modele.cles.executer(SurveillanceExamens.intentionIncident(corps)) { k -> client.signalerIncidentExamen(s.epreuveId, corps, k) }; description = ""; tente = false }
            }
        },
        Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("exa-incident-envoyer"),
    ) { Text("Signaler") }
}

/** Écran du module (registre). */
val ecranSurveillanceExamen = EcranDeclare(MODULE_SURVEILLANCE_EXAMEN) { m, _, _ -> EcranSurveillanceExamen(m) }
