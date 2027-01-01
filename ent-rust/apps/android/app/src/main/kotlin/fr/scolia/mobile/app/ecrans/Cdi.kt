package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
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
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.Cdi
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.EtatConnexion
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.NoticeCdi
import fr.scolia.mobile.core.Profil
import fr.scolia.mobile.core.annulerReservationCdi
import fr.scolia.mobile.core.chercherNoticesCdi
import fr.scolia.mobile.core.demanderPretCdi
import fr.scolia.mobile.core.infosCdi
import fr.scolia.mobile.core.ManuelsEleveCdi
import fr.scolia.mobile.core.accuserManuelsCdi
import fr.scolia.mobile.core.manuelsEnfantCdi
import fr.scolia.mobile.core.mesManuelsCdi
import fr.scolia.mobile.core.mesDemandesPretCdi
import fr.scolia.mobile.core.reglagePretMobileCdi
import fr.scolia.mobile.core.mesPretsCdi
import fr.scolia.mobile.core.pretsEnfantCdi
import fr.scolia.mobile.core.prolongerPretCdi
import fr.scolia.mobile.core.annulerPlaceCdi
import fr.scolia.mobile.core.placesCdi
import fr.scolia.mobile.core.reserverPlaceCdi
import fr.scolia.mobile.core.reserverNoticeCdi
import fr.scolia.mobile.core.demanderTitresCdi
import fr.scolia.mobile.core.titresEnRetardCdi
import kotlinx.coroutines.launch

/** Déclaration de l'écran « CDI » (une ligne dans [RegistreEcrans]). */
val ecranCdi = EcranDeclare(Cdi.MODULE) { m, c, _ -> EcranCdi(m, c) }

// CDI (socle 45, BIB3). L'élève voit **ses** prêts (prolongation), ses réservations (annulation) et cherche au catalogue
// pour réserver quand tout est sorti. La famille voit des nombres et une échéance, jamais un titre (R-CDI3). Le comptoir
// reste sur le web. Rien n'est gardé hors ligne ; un refus du serveur (maximum atteint, retard…) se lit tel quel.

private fun <T> directCdi(v: T): Lecture<T> = Lecture(v, false, System.currentTimeMillis())

@Composable
fun EcranCdi(modele: AppModele, c: EtatConnexion.Connecte) {
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        when (c.espace.profil) {
            Profil.FAMILLE -> {
                Titre("CDI : les prêts de mon enfant")
                AvecEnfants(modele) { e ->
                    Chargeur("cdi-enfant-${e.id}", modele::sessionPerdue, { directCdi(modele.client!!.pretsEnfantCdi(e.id)) }) { p, _ ->
                        Ligne(e.prenom, Cdi.libelleFamille(p), p.prochaineEcheance?.let { "prochaine échéance ${Cdi.jour(it)}" })
                        if (p.enCours > 0) {
                            BoutonEnvoi(modele, "cdi-titres-${e.id}", "Demander les titres au documentaliste", "cdi-titres:${e.id}", "Demande envoyée au documentaliste, qui vous répondra par la messagerie.") { k ->
                                modele.client!!.demanderTitresCdi(e.id, k)
                            }
                        }
                    }
                    Chargeur("cdi-retards-${e.id}", modele::sessionPerdue, {
                        directCdi(try { modele.client!!.titresEnRetardCdi(e.id) } catch (x: ErreurApi.Introuvable) { emptyList() })
                    }) { titres, _ ->
                        if (titres.isNotEmpty()) Text("En retard depuis plus de trois semaines : ${titres.joinToString(", ")}", Modifier.testTag("cdi-retards-${e.id}"))
                    }
                    Manuels(modele, e.id, "Manuels de ${e.prenom}") { modele.client!!.manuelsEnfantCdi(e.id) }
                }
                Text(Cdi.PHRASE_VIE_PRIVEE, style = MaterialTheme.typography.bodySmall)
            }
            else -> MesPretsCdi(modele, c.espace.profil == Profil.ELEVE)
        }
    }
}

@Composable
private fun MesPretsCdi(modele: AppModele, eleve: Boolean) {
    var version by remember { mutableIntStateOf(0) }
    var message by remember { mutableStateOf<String?>(null) }
    Chargeur("cdi-moi-$version", modele::sessionPerdue, { directCdi(modele.client!!.mesPretsCdi()) }) { m, _ ->
        if (eleve) Manuels(modele, "moi", "Mes manuels") { modele.client!!.mesManuelsCdi() }
        Titre("Mes prêts")
        message?.let { Text(it, style = MaterialTheme.typography.bodySmall) }
        if (m.prets.isEmpty()) Text("Aucun prêt en cours.")
        Cdi.pretsTries(m.prets).forEach { p ->
            Ligne(Cdi.libellePret(p), Cdi.libelleEcheance(p))
            ActionCdi(modele, "prolonge-${p.id}", "Prolonger", Cdi.intentionProlongation(p.id), { message = it; version++ }) { k -> modele.client!!.prolongerPretCdi(p.id, k) }
            HorizontalDivider()
        }
        if (m.reservations.isNotEmpty()) Titre("Mes réservations")
        m.reservations.forEach { r ->
            Ligne(r.titre ?: "Document", Cdi.libelleReservation(r))
            ActionCdi(modele, "annule-${r.id}", "Annuler la réservation", Cdi.intentionAnnulation(r.id), { message = it; version++ }) { k -> modele.client!!.annulerReservationCdi(r.id, k) }
            HorizontalDivider()
        }
        if (eleve) MaPlace(modele, version) { message = it; version++ }
        Emprunter(modele, version) { message = it; version++ }
        Recherche(modele) { message = it; version++ }
        Infos(modele)
    }
}

/** Manuels remis et accusé de réception ; rien tant qu'il n'y a ni manuel ni demande. */
@Composable
private fun Manuels(modele: AppModele, cle: String, titre: String, lire: suspend () -> ManuelsEleveCdi) {
    var version by remember { mutableIntStateOf(0) }
    Chargeur("cdi-manuels-$cle-$version", modele::sessionPerdue, { directCdi(lire()) }) { m, _ ->
        val accuse = m.accuse
        if (m.manuels.isNotEmpty() || accuse != null) {
            Titre(titre)
            m.manuels.forEach { Ligne(it.titre, it.codeBarres.ifBlank { null }) }
            if (accuse != null) {
                if (m.manuels.isEmpty()) accuse.liste.forEach { Ligne(it, null) }
                Text(Cdi.phraseAccuse(accuse), style = MaterialTheme.typography.bodySmall)
                if (accuse.accuseLe == null) {
                    BoutonEnvoi(modele, "cdi-manuels-$cle", "J'ai bien reçu ces manuels", Cdi.intentionManuels(accuse.id), "Merci, la réception est confirmée.") { k ->
                        modele.client!!.accuserManuelsCdi(accuse.id, k)
                    }
                }
            }
        }
    }
}

/** CDI-195, 196 : réserver sa place, l'annuler ; rien si aucun créneau n'est réservable. */
@Composable
private fun MaPlace(modele: AppModele, version: Int, termine: (String?) -> Unit) {
    Chargeur("cdi-places-$version", modele::sessionPerdue, { directCdi(modele.client!!.placesCdi()) }) { l, _ ->
        if (l.isNotEmpty()) Titre("Réserver ma place au CDI")
        l.forEach { p ->
            Ligne(Cdi.libellePlace(p), Cdi.detailPlace(p))
            val venue = p.maVenue
            if (venue != null) {
                ActionCdi(modele, "place-annule-$venue", "Annuler ma place", "cdi-place-annule:$venue", termine) { k -> modele.client!!.annulerPlaceCdi(venue, k) }
            } else if (p.empechement == null) {
                ActionCdi(modele, "place-${p.jour}-${p.debut}", "Réserver", Cdi.intentionPlace(p), termine) { k -> modele.client!!.reserverPlaceCdi(p, k) }
            }
            HorizontalDivider()
        }
    }
}

/** Règlement et liens utiles du CDI ; rien si l'établissement n'a rien écrit. */
@Composable
private fun Infos(modele: AppModele) {
    val ouvrir = LocalUriHandler.current
    Chargeur("cdi-infos", modele::sessionPerdue, { directCdi(modele.client!!.infosCdi()) }) { i, _ ->
        if (i.reglement.isNotBlank()) {
            Titre("Règlement du CDI")
            Text(i.reglement)
        }
        if (i.ressources.isNotEmpty()) Titre("Liens utiles")
        i.ressources.filter { it.adresse.startsWith("https://") }.forEach { r ->
            OutlinedButton(
                onClick = { ouvrir.openUri(r.adresse) },
                modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp),
            ) { Text(r.titre) }
        }
    }
}

/** CDI-161 : montré seulement si l'établissement accepte les demandes au téléphone. */
@Composable
private fun Emprunter(modele: AppModele, version: Int, termine: (String?) -> Unit) {
    var code by rememberSaveable { mutableStateOf("") }
    Chargeur("cdi-demandes-$version", modele::sessionPerdue, {
        val c = modele.client!!
        directCdi(if (c.reglagePretMobileCdi().pretMobile) c.mesDemandesPretCdi() else null)
    }) { demandes, _ ->
        if (demandes != null) {
            Titre("Emprunter un document")
            demandes.forEach { d -> Ligne(d.titre, Cdi.libelleDemande(d)) }
            OutlinedTextField(
                code, { code = it.take(40) },
                label = { Text("Le code-barres du document") }, singleLine = true,
                modifier = Modifier.fillMaxWidth().testTag("cdi-code"),
            )
            val saisi = code.trim()
            if (saisi.isNotEmpty()) {
                ActionCdi(modele, "demander-pret", "Demander le prêt", Cdi.intentionDemande(saisi), termine) { k -> modele.client!!.demanderPretCdi(saisi, k) }
            }
        }
    }
}

@Composable
private fun Recherche(modele: AppModele, termine: (String?) -> Unit) {
    var saisie by rememberSaveable { mutableStateOf("") }
    val q = saisie.trim()
    Titre("Chercher au catalogue")
    OutlinedTextField(
        saisie, { saisie = it.take(80) },
        label = { Text("Un titre, un auteur") }, singleLine = true,
        modifier = Modifier.fillMaxWidth().testTag("cdi-recherche"),
    )
    if (q.length >= 2) {
        Chargeur("cdi-notices-$q", modele::sessionPerdue, { directCdi(modele.client!!.chercherNoticesCdi(q)) }) { l, _ ->
            if (l.isEmpty()) Text("Aucun document ne correspond.")
            l.forEach { n -> Notice(modele, n, termine) }
        }
    }
}

@Composable
private fun Notice(modele: AppModele, n: NoticeCdi, termine: (String?) -> Unit) {
    val auteurs = n.auteurs.joinToString(", ") { a -> "${a.prenom.orEmpty()} ${a.nom}".trim() }
    Ligne(n.titre, auteurs.ifBlank { null }, Cdi.libelleDisponibilite(n))
    if (Cdi.reservable(n)) {
        ActionCdi(modele, "reserve-${n.id}", "Réserver", Cdi.intentionReservation(n.id), termine) { k -> modele.client!!.reserverNoticeCdi(n.id, k) }
    }
    HorizontalDivider()
}

/** Bouton d'écriture : une intention, une clé d'idempotence ; le refus du serveur est lu tel quel. */
@Composable
private fun ActionCdi(modele: AppModele, tag: String, libelle: String, intention: String, termine: (String?) -> Unit, appel: suspend (String) -> Any?) {
    var envoi by remember(tag) { mutableStateOf(false) }
    val portee = rememberCoroutineScope()
    OutlinedButton(
        enabled = !envoi,
        modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag(tag),
        onClick = {
            envoi = true
            portee.launch {
                var retour: String? = null
                try {
                    modele.cles.executer(intention) { k -> appel(k) }
                } catch (e: ErreurApi.NonAuthentifie) {
                    modele.sessionPerdue()
                } catch (e: ErreurApi.AppliTropAncienne) {
                    MiseAJour.exiger(e.message)
                } catch (e: kotlinx.coroutines.CancellationException) {
                    throw e
                } catch (e: Exception) {
                    retour = e.message ?: "L'opération n'a pas abouti."
                }
                envoi = false
                termine(retour)
            }
        },
    ) { Text(libelle) }
}
