# `sof-js`, the reference implementation of SQL on FHIR, at the commit of `tests/sql-on-fhir.cs`. `rows.js` says how to ask it.
# The website runs `serve.js` instead.
FROM node:24-alpine@sha256:deb5d6677935319519001805859a80efb24b45a7e9e291f574809f3b938eba6f
ADD --checksum=sha256:bf99ab3877acf7f2d09dd4ac4f79c921538c447e6837b123dababbd037845938 https://github.com/FHIR/sql-on-fhir.js/archive/7fba7909f34b090059e2e715ee7e30df30fa7f9c.zip /source.zip
RUN unzip -q /source.zip && mv /sql-on-fhir.js-*/sof-js /sof-js && rm -r /source.zip /sql-on-fhir.js-*
WORKDIR /sof-js
# `package-lock.json` has the version and hash of each package.
RUN npm ci --omit=dev --ignore-scripts --no-audit --no-fund
COPY rows.js serve.js ./
USER node
# It ends after 10 minutes at the latest, as it would go on in a loop even without whoever asked. That needs `docker run --init`.
ENTRYPOINT ["timeout", "600", "node", "/sof-js/rows.js"]
