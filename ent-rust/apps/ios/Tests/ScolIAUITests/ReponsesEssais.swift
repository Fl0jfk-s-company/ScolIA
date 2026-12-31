#if os(iOS)
/// Réponses fictives des écrans récents sans fixture de contrat (miroir de `ReponsesEssais.kt`).
enum ReponsesEssais {
    static let toutes: [String: String] = [
        "GET /cahier/c2/cours": #"""
        [{"cours_id":"c1","libelle":"Mathématiques","cible":"4B"}]
        """#,
        "GET /cahier/plan-classe/cours/{id}": #"""
        {"cours_id":"c1","libelle":"Mathématiques","cible":"4B","rangees":4,"colonnes":5,"version":1,"modifiable":true, "places":[{"rang":1,"colonne":1,"eleve_id":"e1"},{"rang":1,"colonne":2,"eleve_id":"e2"},{"rang":1,"colonne":3,"eleve_id":"e3"}, {"rang":2,"colonne":1,"eleve_id":"e4"}], "eleves":[{"id":"e1","nom":"Weasley","prenom":"Ginny"},{"id":"e2","nom":"de La Rochefoucauld","prenom":"Jean-Baptiste"},{"id":"e3","nom":"Durand","prenom":"Léo"},{"id":"e4","nom":"Lefebvre-Dubois","prenom":"Anne-Charlotte"},{"id":"e5","nom":"Martin","prenom":"Zoé"},{"id":"e6","nom":"Benali","prenom":"Mohamed"}]}
        """#,
        "GET /cahier/agenda": #"""
        [{"travail":{"id":"t1","matiere_libelle":"Mathématiques","auteur":"M. Durand","type_travail":"a_faire", "titre":"Exercices sur les fractions","consigne":"Faire l'exercice en ligne.","pour_le":"2027-03-10","exercices_travail_id":"tr1"},"fait":false}]
        """#,
        "GET /cahier/c10/travaux/{id}/passation": #"""
        [{"exercice_id":"x1","titre":"Les fractions","consigne":"Coche la bonne réponse.", "nb_questions":2,"bareme":4.0,"tentatives_max":3,"tentatives_faites":0,"duree_accordee_min":15,"peut_commencer":true}]
        """#,
        "POST /cahier/c10/travaux/{id}/exercices/{x}/tentatives": #"""
        {"id":"te1","titre":"Les fractions","consigne":"Coche la bonne réponse.", "numero":1,"secondes_restantes":900,"bareme":4.0,"questions":[{"id":"q1","rang":1,"type":"choix_unique","enonce":"Combien font 1/2 + 1/4 ?", "points":2.0,"choix":[{"id":"a","libelle":"3/4"},{"id":"b","libelle":"2/6"},{"id":"c","libelle":"1/3"}]}]}
        """#,
        "GET /ia/plans": #"""
        [{"id":"p1","termine":false,"etapes":[{"rang":1,"commande_code":"message.envoyer_brouillon","etat":"executee"}, {"rang":2,"commande_code":"message.envoyer_brouillon","etat":"prevue"}]}]
        """#,
        "GET /stages/mes-conventions": #"""
        [{"stage_id":"s1","eleve":"Ginny Weasley","organisme":"Boulangerie du Centre","du":"2027-03-01", "au":"2027-03-12","etat":"signee","a_signer":false,"message_urgence":"Vie scolaire : 01 02 03 04 05"}]
        """#,
        "GET /stages/avenants": #"""
        [{"id":"av1","stage_id":"s1","eleve":"Ginny Weasley","organisme":"Boulangerie du Centre", "nouveau_du":"2027-03-08","nouveau_au":"2027-03-19","motif":"Fermeture de l'entreprise la première semaine","etat":"demande"}]
        """#,
        "GET /stages/mes-allocations": #"{"periodes":[]}"#,
        "GET /stages/offres": "[]",
        "GET /stages/candidatures": "[]",
    ]
}
#endif
